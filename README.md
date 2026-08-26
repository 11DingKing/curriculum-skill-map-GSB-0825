# curriculum-skill-map

版本化的课程能力映射服务：让“课程覆盖了岗位能力”这句话可以从**产业岗位 → 能力层级 →
课程成果 → 先修关系**一路追溯，并能发现某次改版是否悄悄压缩了实践教学。

- 技术栈：Rust（edition 2024）、Axum 0.8、SQLx 0.8、PostgreSQL 16、Cargo workspace。
- 架构：**纯领域库 `curriculum-core`**（图解析、环检测、校验、覆盖计算、版本 diff，
  全部无 I/O）+ **适配器 `curriculum-server`**（HTTP / SQL，只依赖 core 的公开接口，
  core 不反向依赖）。
- **不依赖 Docker**：测试与默认启动使用进程内内存存储；仅当设置 `DATABASE_URL` 时才连
  PostgreSQL，启动自动执行迁移。SQLx 全部使用运行时查询，编译期不需要数据库。

## 原生验证命令

```bash
cargo fmt --check                              # 格式检查
cargo clippy --all-targets -- -D warnings      # 零警告 lint
cargo test                                     # 20 个测试，全部离线可跑
cargo run --bin server                         # 启动服务（内存模式，无需 Docker）
```

启动后监听 `http://127.0.0.1:3000`（可用 `BIND_ADDR` 覆盖），并自动播种内置夹具。

使用 PostgreSQL 16（可选）：

```bash
createdb curriculum_skill_map
DATABASE_URL=postgres://localhost/curriculum_skill_map cargo run --bin server
# 启动时自动执行 crates/server/migrations/0001_init.sql
```

## 数据模型

每个 `catalog_version` 是一份**不可变快照**（草稿可发布；已发布版本不可修改，只能派生下一版）：

| 实体 / 边 | 字段 | 说明 |
| --- | --- | --- |
| `roles` 岗位 | code, name | 如 `ROLE-SM-01` 智能制造系统集成工程师 |
| `skills` 能力 | code, name, level(1-4) | 毕业能力，如 `PLC-L3` |
| `courses` 课程 | code, name, theory_minutes, practice_minutes | 学时以**整数分钟**存储 |
| `standards` 外部行业标准 | code, name | 如 IEC 61131-3 |
| `role_skills` | 岗位 → 能力 | 岗位能力图边 |
| `skill_deps` | 能力 → 先修能力 | 能力进阶图边（与岗位边合为**岗位能力图**） |
| `outcomes` 课程成果 | 课程 → 能力 | 覆盖映射；重复映射只计一次 |
| `prereqs` | 课程 → 先修课程 | **课程先修图**边 |
| `standard_skills` | 标准 → 能力 | 标准对标 |

导入新版本时校验：节点唯一、所有边的**引用完整性**、岗位能力图与先修图**无环**
（自环/互环/长链回边都会被拒绝）；孤立能力（没有任何岗位要求、也没被高阶能力依赖）
产生 warning。

### 覆盖计算与实践占比

- 每项毕业能力由哪些课程覆盖：沿 `outcomes` 映射，`(课程, 能力)` 去重。
- **缺口**：被岗位要求（沿岗位能力图传递闭包）但无课程覆盖的能力。
  - `critical`：被岗位直接要求；`major`：仅被传递性要求。
  - 缺口输出稳定排序：**severity 降序、skill_code 升序**。
  - 每个缺口附带受影响岗位与最短岗位路径（BFS，边按字典序遍历）。
- **实践学时比例**（整数分钟）：
  - 分母 = 所有**可计入毕业要求**的课程分钟数；可计入 = 至少有一条成果映射的课程
    （没有任何成果的课程无法证明任何毕业能力，不计入；每门课只计一次）。
  - `percent = (practice * 100 + total / 2) / total`，四舍五入（half-up）。

### 版本 diff

比较两个版本给出：新增 / 删除的能力、每项能力覆盖课程的增减、实践占比变化
（from/to 百分比、delta、分子分母分钟数）、目标版本仍有缺口的受影响岗位路径。

### 内置智能制造夹具

- 岗位 `ROLE-SM-01`；能力 `PLC-L2`、`PLC-L3`（L3 依赖 L2，岗位直接要求 L3）；
  课程 `COURSE-PLC-201`（理 400 / 实 100）、`COURSE-LAB-220`（理 50 / 实 450）；
  先修 `LAB-220 → PLC-201`；标准 IEC 61131-3 对标两项能力。
- **v1（已发布）**：PLC-201 覆盖 PLC-L2、LAB-220 覆盖 PLC-L3，覆盖完整；
  实践 550 / 总计 1000 = **55%**。
- **v2（草稿）**：从 v1 派生并删除 `COURSE-LAB-220 → PLC-L3` 的成果映射 →
  `PLC-L3` 成为 **critical 缺口**、岗位 `ROLE-SM-01` 路径 `[ROLE-SM-01, PLC-L3]`
  受影响；LAB-220 无成果不再计入毕业要求，实践占比掉到 **20%**（delta -35）。

## 算法复杂度

- 图解析、引用校验：O(V + E)；
- 环检测：迭代式三色 DFS（显式栈，长链不溢出），O(V + E)，环按字典序去重输出；
- 可达闭包：每岗位一次 BFS，O(R·(V + E))；
- 覆盖计算：BTreeMap/BTreeSet 集合运算，O((V + E) log V)；缺口按 severity + code
  稳定排序；
- 版本 diff：技能/覆盖集合差集，O(N log N)；
- 5000 节点双链测试在 debug 构建下 1 秒内完成（测试断言 < 5s）。

## HTTP 接口

| 方法/路径 | 说明 |
| --- | --- |
| `GET /health` | 健康检查 |
| `GET /openapi.json` | OpenAPI 3.1 文档（仓库中同名文件） |
| `GET /versions` | 版本列表 |
| `POST /versions` | 导入新版本（草稿）；校验失败 400 并返回错误明细，版本号冲突 409 |
| `GET /versions/{version}` | 版本快照 |
| `POST /versions/{version}/publish` | 发布草稿（原子 CAS；并发发布仅一个成功，另一个 409） |
| `POST /versions/{version}/derive` | 从已发布版本派生下一版草稿 `{ "new_version": "v3" }` |
| `GET /versions/{version}/coverage` | 覆盖报告（覆盖课程、缺口、实践占比） |
| `GET /diff?from=v1&to=v2` | 版本比较 |

快速体验：

```bash
curl -s http://127.0.0.1:3000/versions/v2/coverage | jq
curl -s "http://127.0.0.1:3000/diff?from=v1&to=v2" | jq
```

## 目录结构

```
crates/core/               # curriculum-core：无 I/O 领域库
  src/model.rs             # 快照模型（岗位/能力/课程/成果/先修/标准）
  src/graph.rs             # 有向图、迭代式环检测、BFS 可达/最短路径、双图解析
  src/validate.rs          # 引用完整性、双图无环、孤立能力告警
  src/coverage.rs          # 覆盖计算、缺口排序、整数分钟实践占比
  src/diff.rs              # 版本 diff
  src/seed.rs              # 智能制造夹具 v1/v2
  tests/core_tests.rs      # 成环/菱形/孤立/舍入/5000 节点等 10 个测试
crates/server/             # curriculum-server：HTTP + SQL 适配器
  src/http.rs              # Axum 路由与错误映射
  src/service.rs           # 应用编排（校验→落库→发布→派生→报告）
  src/repo.rs              # CatalogRepo 端口 + 内存实现（测试/默认启动）
  src/db.rs                # SQLx/PostgreSQL 16 适配器（运行时查询）
  migrations/0001_init.sql # 建表迁移
  openapi.json             # OpenAPI 3.1 文档（原样提供）
  tests/http_tests.rs      # HTTP 级 10 个测试（含并发发布）
```
