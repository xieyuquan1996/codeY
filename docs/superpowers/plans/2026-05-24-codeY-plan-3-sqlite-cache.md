# Plan 3 — SQLite Cache Backend

**前置 tag**：`v0.2.1-plan-2-review`。完成后 tag `v0.3.0-plan-3-complete`。

**目标**：加一个 `SqliteCache` 实现，跨进程重启依然命中；让 cache 命中可用 SQL 客户端直接 inspect。

**TBD 已锁**（来自 overview）：
- rusqlite + tokio::task::spawn_blocking（不用 sqlx）
- v1 不做 TTL（等 Plan 4 引 http.get 时一起做）
- `SqliteCache::new(path)` 调用方传路径（不假设 ~/.codey）

**附带修一项 Plan 2 遗漏**：spec §5.2 写 `CacheEntry` 应含 `created_at`，但 Plan 2 实现里没加。Plan 3 顺手补上（每个 task 文档里会标）。

---

## 文件改动总览

```
Cargo.toml                                — workspace.dependencies 加 rusqlite
core/runtime/Cargo.toml                   — [dependencies] 加 rusqlite
core/runtime/src/cache.rs                 — CacheEntry 加 created_at_unix_ms 字段
core/runtime/src/cache_sqlite.rs          — 新：SqliteCache
core/runtime/src/executor.rs              — put CacheEntry 时填 created_at_unix_ms
core/runtime/src/lib.rs                   — export SqliteCache
core/runtime/tests/sqlite_cache.rs        — 新：单元测试
core/runtime/tests/integration_sqlite.rs  — 新：hello-world 端到端用 sqlite
README.md                                 — quick-start 加 sqlite 一段
docs/superpowers/specs/2026-05-24-codeY-design.md — §5.2 注明 sqlite 已落地
```

总计 6 commit。

---

## 依赖增加

`Cargo.toml` workspace.dependencies 加：

```toml
rusqlite = { version = "0.32", features = ["bundled"] }
```

`bundled` 让 sqlite3 编进二进制，避免系统库版本差异。

`core/runtime/Cargo.toml` `[dependencies]` 加：

```toml
rusqlite = { workspace = true }
```

---

## Task A — CacheEntry 加 created_at_unix_ms 字段（Plan 2 补丁）

**文件**
- 改：`core/runtime/src/cache.rs`
- 改：`core/runtime/src/executor.rs`
- 改：`core/runtime/tests/cache.rs`（如有 CacheEntry literal 构造，补字段）
- 改：`core/runtime/tests/integration_hello_world.rs`（CountingCache 内部如有 CacheEntry literal）

**步骤**

1. 在 `cache.rs` 修改：
   ```rust
   #[derive(Clone, Debug)]
   pub struct CacheEntry {
       pub output: JsonValue,
       pub tool_version: String,
       pub exec_ms: u64,
       pub created_at_unix_ms: i64,
   }
   ```

2. `executor.rs` put 时填字段：
   ```rust
   CacheEntry {
       output: output.clone(),
       tool_version: tool.version().to_string(),
       exec_ms: started.elapsed().as_millis() as u64,
       created_at_unix_ms: std::time::SystemTime::now()
           .duration_since(std::time::UNIX_EPOCH)
           .map(|d| d.as_millis() as i64)
           .unwrap_or(0),
   }
   ```

3. 跑 `cargo build --workspace` —— 找出所有 CacheEntry literal 构造点，逐一补字段。测试里的 literal 用 `created_at_unix_ms: 0` 即可（值在测试逻辑里不重要）。

4. **验证**：`cargo test --workspace` 全绿。

5. **Commit**：
   ```
   feat(runtime): CacheEntry adds created_at_unix_ms

   Spec §5.2 lists created_at as part of cache Value but Plan 2
   implementation omitted it. Adding now since Plan 3 sqlite
   backend needs to persist it.

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task B — SqliteCache scaffold + schema + constructor

**文件**
- 改：`Cargo.toml`、`core/runtime/Cargo.toml`
- 新：`core/runtime/src/cache_sqlite.rs`
- 改：`core/runtime/src/lib.rs`

**步骤**

1. 改 `Cargo.toml`：加 `rusqlite` 到 workspace.dependencies（见上）。
2. 改 `core/runtime/Cargo.toml`：`[dependencies]` 加 `rusqlite = { workspace = true }`。
3. 新 `core/runtime/src/cache_sqlite.rs`：
   ```rust
   use std::path::Path;
   use std::sync::{Arc, Mutex};

   use async_trait::async_trait;
   use rusqlite::Connection;
   use serde_json::Value as JsonValue;

   use crate::cache::{Cache, CacheEntry};

   const SCHEMA_V1: &str = "
       CREATE TABLE IF NOT EXISTS cache_v1 (
           key                TEXT PRIMARY KEY NOT NULL,
           output             BLOB NOT NULL,
           tool_version       TEXT NOT NULL,
           exec_ms            INTEGER NOT NULL,
           created_at_unix_ms INTEGER NOT NULL
       );
   ";

   pub struct SqliteCache {
       conn: Arc<Mutex<Connection>>,
   }

   impl SqliteCache {
       pub fn new(path: impl AsRef<Path>) -> Result<Self, rusqlite::Error> {
           let conn = Connection::open(path)?;
           conn.execute_batch(SCHEMA_V1)?;
           Ok(Self { conn: Arc::new(Mutex::new(conn)) })
       }

       /// In-memory sqlite — convenient for tests.
       pub fn in_memory() -> Result<Self, rusqlite::Error> {
           let conn = Connection::open_in_memory()?;
           conn.execute_batch(SCHEMA_V1)?;
           Ok(Self { conn: Arc::new(Mutex::new(conn)) })
       }
   }
   ```
4. 改 `core/runtime/src/lib.rs`：
   ```rust
   pub mod cache_sqlite;
   pub use cache_sqlite::SqliteCache;
   ```
5. **验证**：`cargo build --workspace` 通过。
6. **Commit**：
   ```
   feat(runtime): SqliteCache scaffold + cache_v1 schema

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task C — impl Cache for SqliteCache（get / put via spawn_blocking）

**文件**
- 改：`core/runtime/src/cache_sqlite.rs`

**步骤**

1. impl Cache（追加到 cache_sqlite.rs）：
   ```rust
   #[async_trait]
   impl Cache for SqliteCache {
       async fn get(&self, key: &str) -> Option<CacheEntry> {
           let conn = self.conn.clone();
           let key = key.to_string();
           tokio::task::spawn_blocking(move || {
               let conn = conn.lock().expect("sqlite mutex poisoned");
               conn.query_row(
                   "SELECT output, tool_version, exec_ms, created_at_unix_ms
                    FROM cache_v1 WHERE key = ?1",
                   [&key],
                   |row| {
                       let blob: Vec<u8> = row.get(0)?;
                       let output: JsonValue = serde_json::from_slice(&blob)
                           .map_err(|e| rusqlite::Error::FromSqlConversionFailure(
                               0, rusqlite::types::Type::Blob, Box::new(e)))?;
                       Ok(CacheEntry {
                           output,
                           tool_version: row.get(1)?,
                           exec_ms: row.get::<_, i64>(2)? as u64,
                           created_at_unix_ms: row.get(3)?,
                       })
                   },
               ).ok()
           })
           .await
           .ok()
           .flatten()
       }

       async fn put(&self, key: String, entry: CacheEntry) {
           let conn = self.conn.clone();
           let blob = match serde_json::to_vec(&entry.output) {
               Ok(b) => b,
               Err(_) => return,  // 序列化失败静默丢弃，与 InMemoryCache 行为对齐
           };
           let _ = tokio::task::spawn_blocking(move || {
               let conn = conn.lock().expect("sqlite mutex poisoned");
               conn.execute(
                   "INSERT OR REPLACE INTO cache_v1
                    (key, output, tool_version, exec_ms, created_at_unix_ms)
                    VALUES (?1, ?2, ?3, ?4, ?5)",
                   rusqlite::params![
                       key,
                       blob,
                       entry.tool_version,
                       entry.exec_ms as i64,
                       entry.created_at_unix_ms,
                   ],
               )
           })
           .await;
       }
   }
   ```

2. **验证**：`cargo build --workspace` 通过；clippy 干净（注意 `mutex poisoned` 用 `expect` 是 v1 简化，poisoning 在 cache 路径意味着 panic 级别 bug，让它崩比安全降级更好）。

3. **Commit**：
   ```
   feat(runtime): SqliteCache impl Cache via spawn_blocking

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task D — 单元测试（put/get/miss/persistence）

**文件**
- 新：`core/runtime/tests/sqlite_cache.rs`

**步骤**

1. 测试 1：put → get 命中
   ```rust
   #[tokio::test]
   async fn put_then_get_returns_entry() {
       let cache = SqliteCache::in_memory().unwrap();
       cache.put("k1".into(), CacheEntry {
           output: json!({"v": 1}),
           tool_version: "0.1.0".into(),
           exec_ms: 5,
           created_at_unix_ms: 123,
       }).await;
       let got = cache.get("k1").await.unwrap();
       assert_eq!(got.output, json!({"v": 1}));
       assert_eq!(got.created_at_unix_ms, 123);
   }
   ```

2. 测试 2：get miss 返回 None
   ```rust
   #[tokio::test]
   async fn get_unknown_key_is_none() {
       let cache = SqliteCache::in_memory().unwrap();
       assert!(cache.get("nope").await.is_none());
   }
   ```

3. 测试 3：跨实例持久化（开/关 + reopen 同 path）
   ```rust
   #[tokio::test]
   async fn entries_persist_across_reopens() {
       let dir = tempdir().unwrap();
       let path = dir.path().join("c.db");
       {
           let cache = SqliteCache::new(&path).unwrap();
           cache.put("k".into(), CacheEntry { /* ... */ }).await;
       }  // 实例 drop，conn close
       let cache = SqliteCache::new(&path).unwrap();
       let got = cache.get("k").await.unwrap();
       assert_eq!(got.output, json!(/* same */));
   }
   ```

4. 测试 4：INSERT OR REPLACE 真的覆盖
   ```rust
   #[tokio::test]
   async fn put_with_same_key_replaces() {
       let cache = SqliteCache::in_memory().unwrap();
       cache.put("k".into(), entry_with_output(json!(1))).await;
       cache.put("k".into(), entry_with_output(json!(2))).await;
       assert_eq!(cache.get("k").await.unwrap().output, json!(2));
   }
   ```

5. **验证**：`cargo test -p codey-runtime sqlite_cache` 全绿。
6. **Commit**：
   ```
   test(runtime): SqliteCache unit tests (put/get/miss/persistence)

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task E — 集成测试：hello-world 用 SqliteCache 跨进程命中

**文件**
- 新：`core/runtime/tests/integration_sqlite.rs`

**步骤**

1. 拿 integration_hello_world.rs 的 hello_world_plan + make_registry helper（直接复用：可以 `mod common; use common::*` 把 helper 抽出来，或本文件内复制一份——v1 范围内复制更简单，避免改 hello_world 文件）。

2. 写测试：
   ```rust
   #[tokio::test]
   async fn sqlite_cache_hits_across_two_executions() {
       let dir = tempdir().unwrap();
       let readme = dir.path().join("README.md");
       let package = dir.path().join("package.json");
       std::fs::write(&readme, "hello").unwrap();
       std::fs::write(&package, r#"{"name":"x"}"#).unwrap();
       let cache_path = dir.path().join("cache.db");

       let registry = Arc::new(make_registry(dir.path().to_path_buf()));
       let compiled = compile(&hello_world_plan(readme, package), &registry).unwrap();

       // 第一次执行，建 sqlite cache，所有 pure node 写入
       let cache = Arc::new(SqliteCache::new(&cache_path).unwrap());
       let out1 = execute(&compiled, registry.clone(), cache).await.unwrap();

       // 第二次执行：新开一个 SqliteCache 实例（模拟进程重启），同 path
       // 用 CountingCache 包一层，断言这次没新增 put
       let inner = Arc::new(SqliteCache::new(&cache_path).unwrap());
       let counting = Arc::new(CountingSqliteCache::new(inner));
       let out2 = execute(&compiled, registry, counting.clone()).await.unwrap();

       assert_eq!(out1, out2);
       assert_eq!(counting.puts(), 0);
   }
   ```
   `CountingSqliteCache` 在本测试文件内 inline 定义（同 CountingCache 模式但 inner 是 SqliteCache）。

3. **验证**：`cargo test -p codey-runtime sqlite_cache_hits` 绿。
4. **Commit**：
   ```
   test(runtime): integration — SqliteCache survives process-restart simulation

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

---

## Task F — README + spec + tag

**文件**
- 改：`README.md`
- 改：`docs/superpowers/specs/2026-05-24-codeY-design.md`

**步骤**

1. README 在 Runtime Quick Start 后加一小节：
   ```markdown
   ### Persistent cache

   Swap `InMemoryCache` for `SqliteCache::new(path)` to persist cache hits across process restarts:

       use codey_runtime::SqliteCache;
       let cache = Arc::new(SqliteCache::new("./codey-cache.db")?);
       let output = execute(&compiled, registry, cache).await?;

   Any SQL client can inspect `cache_v1` — useful for debugging cache key collisions.
   ```

2. spec §5.2 加边注，注明 v1.0 已落地 sqlite + in-memory 两个后端；TTL 未做（标 Plan 4）。

3. fmt + clippy 干净；全 workspace 测试通过。

4. **Commit**：
   ```
   docs: README + spec for SqliteCache; Plan 3 cleanup

   Co-Authored-By: Claude Opus 4.7 <noreply@anthropic.com>
   ```

5. **Tag**：
   ```bash
   git tag -a v0.3.0-plan-3-complete -m "Plan 3 complete: SQLite cache backend

   - SqliteCache implements Cache via rusqlite + tokio::spawn_blocking
   - In-memory + file-backed constructors
   - CacheEntry.created_at_unix_ms added (Plan 2 spec compliance backfill)
   - Persistence verified across simulated process restart

   Plan 3 complete. Plan 4 (agent loop + Claude API + http.get + TTL) can begin."
   ```

---

## 完工检查清单

- [ ] A: CacheEntry.created_at_unix_ms 字段 + executor 填值
- [ ] B: SqliteCache scaffold + 建表
- [ ] C: impl Cache（get/put）
- [ ] D: 单元测试 4 个
- [ ] E: 集成测试跨进程命中
- [ ] F: README + spec + tag

## v1.0 已知简化（明确推后）

- **TTL** → Plan 4（随 http.get tool 落地）
- **Connection pool**：v1 用单 Mutex<Connection>；并发瓶颈出现再上 r2d2
- **DB migrations**：v1 表只有 cache_v1，未来 breaking 时引入 schema_meta 表
- **vacuum / size cap**：v1 不做 cache eviction；Plan 6 rollout 时再考虑
