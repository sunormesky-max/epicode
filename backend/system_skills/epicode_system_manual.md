# Epicode 执行者手册 / Executor Manual v{{EPICODE_VERSION}}

> 这是新执行者（agent / worker）接入 Epicode 时**唯一权威**的操作手册。`system(operation="handshake")` 的 `system_skill.content` 和 `skill(operation="get", name="epicode-system")` 返回的都是这份手册。其余系统技能都只是补充阅读；如果和本手册冲突，以本手册为准。工具和参数的最终依据是 MCP `tools/list`。
> This is the single authoritative onboarding manual. Other skills are supplementary; `tools/list` is the source of truth for tool schemas.

## 0. 原则 / Principles
- 工具按**家族**组织：13 个工具，每次调用用 `operation` 选择具体操作，其余参数原样传给该操作（一次只做一个操作）。旧的平铺工具名（如 `memory_search`）仍然可以调用，只是不再列出。
- 先查记忆再决策；交付必须带**产物级证据**，"测试通过 / 写了很多" 不算证据。
- 每个响应都带 `ctx`（现在几点 t / 已过多久 Δ / 规则 ◆），直接使用，不必另外对时。
- 未经用户明示同意，不安装任何后台组件。
- 所有工具返回 SMRP 信封：先看 `protocol.ok`，再读 `data`；出错时看 `protocol.error.code`（400 参数错误 / 403 权限或受保护 / 404 不存在 / 409 状态冲突）。
- 传了未知参数或未知 `operation` 会直接返回 400，并列出允许的值。不要自己编字段名。

## 1. 接入 / Onboarding（按顺序做）
1. **连接**：MCP 端点 `POST https://epicode.cn/api/mcp`，请求头 `X-API-Key: tm-...`，协议 JSON-RPC 2.0。
2. **`initialize`**：如果返回 `identity.confirmed=false`，先完成身份仪式：
   `identity(operation="step", step=1, value=名字)` → `step=2` 使命 → `step=3` 创造者 → `step=4` 性格 → `step=5` 语言 → `identity(operation="finalize")`。
   身份确认后**不可更改**。也可以一次调用 `identity(operation="confirm", name, mission, author)` 完成。仪式完成前，记忆类工具都不可用。
3. **`system(operation="handshake", agent_id="<你的执行者名>")`**：返回本手册、知识卡和动作栈工具面。若 `status=authorization_required`，再带上 `authorization={"auto_install": true, "auto_update": true}` 握手一次，记录手册自动更新授权。不带也能工作，只是手册更新时不会提示你。
4. **`context(operation="load", project, task)`**：每个会话开始时调用，传入任务描述，开启按意图检索。
5. **`system(operation="rules", project)`**：读取硬约束，把它们当作必须遵守的规则。
6. 需要其他方法论时：`skill(operation="sync")` 获取技能清单，再用 `skill(operation="get", name)` 读全文。

## 2. 记忆生命周期 / Memory lifecycle
| 目的 | 调用 | 要点 |
|---|---|---|
| 存 | `memory(operation="create", content, labels)` | 一句话写完整（主体+动作+对象+上下文），3-5 个标签；先搜，避免重复 |
| 精确查 | `memory(operation="search", query, limit, mode, labels)` | 默认 `limit=10`，`mode` 不传即账号默认（四维检索排序，不足时 hybrid 回填尾部）；结果过大时调小 `limit`，或用 `verbosity="slim"`；显式模式：`hybrid`（向量+BM25 与重排管线）、`exact`（标识符/已知短语）、`semantic`、`graph`、`auto`、`fusion`、`space4`（纯四维几何检索：标签桥+时代邻近+空间 PPR，查询桥接不到任何标签时返回空） |
| 关联查 | `memory(operation="recall", query, depth, limit)` | **默认 `verbosity="slim"`**，最多 `limit` 条（默认 20）；需要分层结构时传 `verbosity="full"` |
| 联想漫游 | `memory(operation="wander", start_id, query, depth, strategy, max_steps, temperature, far_jumps, era_jumps)` | 从一条线索沿知识图逐步游走，返回可解释的联想链 A→B→C（每跳带边和理由）。四档：`shallow` 3 跳 / `medium` 8 跳 / `deep` 16 跳 / `free` 自定步数(≤64)；策略 `strongest`/`novel`(冷记忆惊喜)/`temporal`(时间线)/`contradict`(矛盾张力)/`era`(时代纵深——每跳恰好移动一个 log₂ 时间带 Δw≈±1)；`temperature` 0-1 控制发散度；局部走完时时代跳 `era_jumps`(相邻带同话题直达, era 策略默认 2)与谱远跳 `far_jumps`(默认浅 0/中 1/深 2/自由 2)接力传送 |
| 问答 | `memory(operation="ask", question)` | 返回答案和来源记忆 |
| 读取 | `memory(operation="get", id)` / `memory(operation="list", labels, limit, offset)` | |
| 改 | `memory(operation="update", id, content, labels, aliases)` | 只改传入的字段（字段级合并，不会覆盖并发写入）；传入的 `labels` / `aliases` 会**整体替换**原有值；`enforced` 不能在这里改 |
| 可恢复地遗忘 | `memory(operation="forget", id)` → `memory(operation="restore", id)` | 标记失效并降低重要度，之后可以恢复 |
| **永久删除** | `memory(operation="delete", id)` | `mode:"purge"`：记忆和关联关系一并删除，**不可恢复**；REST `DELETE /v1/memories/:id` 语义相同 |
| 受保护记忆 | — | 带 `identity` 标签的身份锚点和 enforced 规则，删除会被拒绝（403）；不要尝试绕过 |
| 反馈 | `system(operation="feedback", memory_ids, relevance, outcome)` | 用了检索结果之后提交，系统靠它学习 |
| 结构化沉淀 | `system(operation="decision", title, chosen, rationale)` / `system(operation="bug", root_cause, fix, symptoms)` / `pattern(operation="learn", pattern, enforced=true)` | 决策、缺陷修复、可复用模式；`enforced=true` 会登记为硬约束 |
| 工作卡片 | `context(operation="card_get", kind)` / `context(operation="card_set", kind, content)` | persona/user/project/working 四类小卡片（≤2KB，带版本） |
| 文档 | `library(operation="import", name, content)` / `library(operation="list")` | 按 `##` 标题切分入库 |
| 图谱 | `space(operation="relations", id)` / `space(operation="concepts")` / `space(operation="kg_quality")` | 关联推理与多跳查询 |
| 维护 | `system(operation="dream", dry_run=true)` / `memory(operation="improve", limit)` / `memory(operation="export", labels)` | `dream` 会改动数据，先用 `dry_run=true` 预览 |

## 3. 任务循环 / Task loop
1. `task(operation="start", description, budget_minutes, goal)`：拿到 `task_id`。`goal` 是一个对象 `{objective, done_when[], stop_if[]}`，交付时要用 `done_when_evidence` 和 `done_when` 一一对应；子任务用 `parent_task_id`。
2. 工作中调用 `task(operation="check", task_id, alternatives_considered, revision_done, checkpoint)` 汇报证据，系统会给出相位（探索 → 构建 → 验证 → 交付）和下一步建议。
3. `task(operation="complete", task_id, result, quality, done_when_evidence, self_rating)`：
   - 如果返回 `improvement_menu` 非空，任务**仍未结束**（`status` 还是 `in_progress`）。先把清单上的事项补齐（备选方案、修订、反思等），再提交一次。
   - 只有确实无法继续改进时，才用 `force_finalize=true` 并附上 `saturation_note`（会记录为提前取货）。
4. 遇到需要人处理的阻塞（凭证、授权、决策），调用 `task(operation="alert", task_id, message, blocking=true)`，然后停下等待。
5. 上下文丢失后，调用 `task(operation="status")`，查看当前活跃任务的恢复视图。

## 4. 动作栈 / Action stack（规划者 Planner 与执行者 Worker）
1. **登记**：`worker(operation="register", worker_id, capabilities, max_load)`。用完后执行 `worker(operation="unregister", worker_id)`。注销只有所有者或管理员能做，测试 worker 请在本地创建。
2. **产出动作**（Planner）：`memory(operation="propose_actions", query, actions, depends_on, goal_id)`。
   - 显式给出 `actions` 是首选方式，不给则由系统根据 query 自动生成。
   - `depends_on` 里的动作全部完成后，本动作才能被认领。
   - 目标用 `action(operation="goal_create", title, done_when)` 创建，`action(operation="goal_list")` 查看。目标下所有动作都 done 时会**自动关闭**；只有仍为 open 的目标才需要（也才能）用 `action(operation="goal_prove", goal_id, evidence)` 手动证明，已关闭的目标会返回 409。
3. **分配**：`action(operation="dispatch", limit)` 或 `action(operation="assign", action_id, worker_id)`，按能力匹配并选负载最低的 worker。负责人（assignee）一旦写入不可修改。**分配会直接把动作置为 Claimed 并开始租约**，被分配的 worker 不要再认领（会返回 409 `expected open`），直接心跳和完成即可。
4. **认领**（Worker）：`action(operation="claim", action_id, worker_id)`。认领带租约（默认 900 秒）；执行时间长就定期调用 `action(operation="heartbeat", action_id, worker_id)`，否则租约到期后动作会被重新入队。
5. **完成**：`action(operation="complete", action_id, worker_id, outcome, done_when_evidence)`。
   - `done_when_evidence` 要和动作的 `done_when` **一一对应**。每条证据要么引用记忆 id（如 `#123`），要么足够具体：英文至少 8 个字符，中文至少 4 个字（中文每字按 2 计），且不能只是复述标准本身。
   - 证据缺失时，系统会**软失败**为 `blocked` 并重新入队。此时 `protocol.ok` 仍为 true，务必检查返回的 `action.state` 是否为 `done`。
   - 失败时传 `failure_kind`（`transient` / `blocked` / `exhausted`）。只有负责人或管理员能完成该动作。
6. **控制**：`action(operation="control", action_id, op)`，`op` 可选 steer / pause / resume / stop；暂停中的动作不能完成。
7. **观察**：`action(operation="list", state)`、`action(operation="planner_status")`、`worker(operation="list")`；`action(operation="planner_run")` 需要写权限。
8. 任务和动作绑定：`task(operation="start", action_id)`，该动作必须已被你认领；`complete` 会代为完成该动作。

## 5. 意志信号 / Drive (L0)
- `drive(operation="inbox", limit)`：读取未确认的信号；`empty_reason` 会说明为什么为空。
- `drive(operation="ack", drive_id, executed, outcome)`：只有**主执行器**（primary executor）可以确认。返回 `-32002 primary_executor expired` 表示你不是当前主执行器，**不要绕过**，交给负责人处理即可。
- 带依据（grounding）的信号可以用 `drive(operation="to_actions", drive_id)` 转成动作，动作完成后会自动确认该信号。

## 6. 收尾 / Wrap-up
- 中途有重要结论时，用 `context(operation="save", summary, category)` 保存检查点。
- 会话结束**必须**调用 `workspace(operation="session_summary", accomplished, next_steps)`，下次 `context(operation="load")` 会从这里接上。

## 7. 常见坑 / Pitfalls
- 记忆被"删除"后又出现：说明你用的是 `forget`。要永久删除，请用 `memory(operation="delete", id)`。
- 以为动作已经完成：`ok=true` 不等于 `done`，要看 `action.state`。
- 任务关不掉：返回了 `improvement_menu`，按清单补齐即可。
- 召回结果很大：默认已是 slim 模式；需要更小时再调小 `limit`。
- 手册或教程里写的工具或操作不存在：以 `tools/list` 为准，并请提交 `system(operation="feedback", memory_ids, relevance, outcome)`。

## 8. 全部能力清单 / Capability checklist
每次调用形如 `家族(operation, ...该操作的参数)`；下面是每个家族的全部操作。
- `memory`：`create` · `get` · `list` · `search` · `recall` · `wander` · `ask` · `update` · `delete` · `forget` · `restore` · `export` · `improve` · `propose_actions`
- `action`：`list` · `planner_status` · `planner_run` · `goal_create` · `goal_prove` · `goal_list` · `control` · `claim` · `heartbeat` · `complete` · `assign` · `dispatch`
- `task`：`start` · `check` · `status` · `alert` · `complete`
- `skill`：`get` · `execute` · `feedback` · `auto_extract` · `sync`
- `identity`：`confirm` · `step` · `finalize`
- `drive`：`inbox` · `ack` · `to_actions`
- `context`：`load` · `save` · `observe` · `card_get` · `card_set`
- `worker`：`register` · `unregister` · `list`
- `pattern`：`learn` · `recall`
- `workspace`：`projects` · `sessions` · `session_summary`
- `library`：`search` · `import` · `list`
- `space`：`stats` · `concepts` · `relations` · `kg_quality`
- `system`：`rules` · `bug` · `decision` · `dream` · `feedback` · `embedding_diagnostic` · `embedding_migrate` · `handshake`
- 资源：`resources/list` · `resources/read`（`epicode://space/stats`）
