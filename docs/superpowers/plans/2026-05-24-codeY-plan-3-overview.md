# Plan 3 — SQLite Cache Backend 总览

**前置 tag**：`v0.2.1-plan-2-review`。完成后 tag `v0.3.0-plan-3-complete`。

**目标**：把 Plan 2 的 `InMemoryCache` 之外加一个持久化后端 `SqliteCache`，让 cache 跨进程重启依然有效；同时让 cache 命中可视化（任何 SQL 客户端都能直接 select）。

**范围决策（已锁）**
- 只加 sqlite 后端，不动现有 `Cache` trait 形态（除非 TBD-2 选了 TTL）
- 现有 `InMemoryCache` 保留（测试 + 短生命周期场景仍有用）
- 不引入 migration framework（v1 表少，`CREATE TABLE IF NOT EXISTS` 兜底）

---

## 子任务清单

| Task | 名称 | 文件 / crate |
|---|---|---|
| A | 加 rusqlite 依赖 + cache_v1 schema 常量 | core/runtime/Cargo.toml + src/cache_sqlite.rs |
| B | `SqliteCache::new(path)` + 初始化建表 | core/runtime/src/cache_sqlite.rs |
| C | impl Cache: get/put via `tokio::task::spawn_blocking` 包 `Mutex<Connection>` | 同上 |
| D | TTL（条件：见 TBD-2） | 视决策 |
| E | 单元测试：put→get / miss / restart persist | core/runtime/tests/sqlite_cache.rs |
| F | 集成测试：hello-world plan 用 SqliteCache 跑两次，第二次 puts=0 | core/runtime/tests/integration_sqlite.rs |
| G | README quick-start 加 sqlite 一段 + tag | README.md |

总计：~7 commit（D 视 TBD 而定）。

---

## TBD（需要决策）

**TBD-1：SQL 客户端选 rusqlite + spawn_blocking，还是 sqlx？**
- 选项 A（推荐）：**rusqlite** + `tokio::task::spawn_blocking` 包同步 API。依赖体量 ~20 crate；sqlite 操作微秒级，blocking 线程池吞得下。
- 选项 B：**sqlx**（feature=sqlite + runtime-tokio）。原生 async 但依赖 ~80 crate；编译时 SQL 校验对 cache 这种简单表用不上。
- 我倾向 A：cache 表只有 1 张、操作只有 get/put，sqlx 的优势用不上；rusqlite 编译快、二进制小。

**TBD-2：v1 是否实现 TTL（按 tool 声明 `cache_ttl_secs`）？**
- 选项 A：实现。Tool trait 加 `fn cache_ttl_secs(&self) -> Option<u64> { None }`；executor get cache 后比对 `entry.created_at + ttl` 与 now，过期则当 miss。spec §5.2 列 ttl 是 v1 决策，但 Plan 2 没做。
- 选项 B（推荐）：v1 不做。理由：当前 3 个 builtin tool 全是 pure（fs.read、fs.write、text.concat），没有需要 TTL 的（HTTP/网络 tool 在 Plan 4+ 才加）；做了等于死代码。
- 我倾向 B：等 Plan 4 引入 `http.get` 这类需要 TTL 的 tool 时再补。Plan 4 task 里加一句"TTL 同步落地"。

**TBD-3：cache db 文件路径怎么传？**
- 选项 A（推荐）：`SqliteCache::new(path: impl AsRef<Path>) -> Result<Self, ...>` —— 调用方完全控制路径。集成测试用 tempdir，生产 SDK 层（Plan 8）决定默认。
- 选项 B：内部默认 `~/.codey/cache.db` + env override。引入 dirs 依赖、跨平台路径分歧——v1 推迟。
- 我倾向 A：runtime crate 不假设文件系统布局。

---

## 与 Plan 2 的接口

- `SqliteCache` impl 现有 `Cache` trait —— Plan 2 的 `execute(..., cache: Arc<dyn Cache + Send + Sync>)` 不动
- `CacheEntry` 不动（除非 TBD-2 选 A，需要加 `created_at_unix_ms: i64`）
- 集成层（Plan 8 SDK）由 caller 决定用哪种 cache

---

## 工作量预估

类比 Plan 2 MVE（9 task / 1500 LOC）：Plan 3 ~6-7 task / ~400 LOC / 半天能完成。

---

## 后续 Plan 预告（不在 Plan 3 范围）

- Plan 4：Agent loop + Claude API + on_error::AskModel + 第一个网络 tool（http.get → 触发 TTL 实现）
- Plan 5：MCP bridge
- Plan 6：Rollout/Resume
- Plan 7：v1.1 OS-level sandbox
- Plan 8：SDK + CLI 包装
