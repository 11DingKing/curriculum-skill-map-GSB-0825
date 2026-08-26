# Curriculum Skill Map

A versioned curriculum-to-competency mapping service for smart-manufacturing
programmes. It lets a programme director trace the chain **industry role →
competency level → course outcome → prerequisite** without relying on gut
feeling, and detect when a revision silently compresses practical teaching.

## Architecture

The workspace is split into two crates so that the core logic is trivially
testable and has no I/O dependencies:

```
crates/
├── domain/    Pure library: graph validation, cycle detection, coverage,
│              gap analysis, version diff. No Axum / SQLx / Tokio.
└── server/    HTTP adapter (Axum) + SQL adapter (SQLx / PostgreSQL 16).
               Depends only on the domain crate's public interface.
migrations/    PostgreSQL schema migrations (run automatically on startup).
```

The HTTP and SQL layers depend on the **public interface** of `curriculum-domain`
only; the domain crate never imports Axum, SQLx or Tokio. This is enforced by
Cargo (the domain `Cargo.toml` has no such dependencies).

## Tech stack

| Component | Choice |
|-----------|--------|
| Language | Rust stable 1.93 (edition 2024) |
| HTTP framework | Axum 0.8 |
| Database | PostgreSQL 16 (via SQLx 0.8) |
| Async runtime | Tokio |
| Serialization | serde / serde_json |

The server **does not require Docker** for tests or local startup. Without a
`DATABASE_URL` it uses an in-memory repository seeded with the built-in
smart-manufacturing fixtures. When `DATABASE_URL` is set it uses PostgreSQL and
runs migrations automatically.

## Data model

A `CatalogVersion` is an immutable snapshot containing:

| Field | Description |
|-------|-------------|
| `skills` | Competencies with a code, name, level (L1–L5) |
| `roles` | Job roles (e.g. `ROLE-SM-01`) |
| `courses` | Courses with `theory_minutes` and `practice_minutes` |
| `standards` | External industry standards linked to skills |
| `role_skill_edges` | **Role-competency graph**: role → skill |
| `skill_prereq_edges` | **Prerequisite graph**: skill → prerequisite skill |
| `course_skill_mappings` | Which courses cover which skills |

### Two directed graphs

1. **Role-competency graph** (`role → skill`).
2. **Prerequisite graph** (`skill → prerequisite skill`).

On import both graphs are checked for:

- **Reference completeness** — every edge endpoint must exist.
- **Acyclicity** — no directed cycles (detected via iterative three-colour DFS).

### Version lifecycle

- New versions start as `Draft`.
- A draft can be `Published` (atomic compare-and-set; concurrent publish
  requests result in exactly one success).
- Published versions are **immutable** — they cannot be modified or re-published.
- A new draft can only be **derived** from a published parent.

## Algorithms and complexity

Let `V` = number of skill/role nodes and `E` = number of edges.

| Operation | Algorithm | Complexity |
|-----------|-----------|------------|
| Reference validation | Set membership over all edges | O(V + E) |
| Cycle detection | Iterative DFS, three-colour marking | O(V + E) |
| Topological sort | Kahn's algorithm | O(V + E) |
| Transitive skill closure (role → skills) | BFS over role edges + prereq edges | O(V + E) |
| Reverse closure (skill → affected roles) | DFS over reverse prereq graph | O(V + E) |
| Coverage computation | Map / set deduplication + BFS | O(V + E) |
| Gap analysis | Coverage + role closure, then stable sort | O((V + E) log V) |
| Practice ratio | Single pass over counting courses | O(C) |
| Version diff | Set differences over both versions | O(V + E) |

### Practice ratio

Practice percentage is computed with **integer minutes only** (no floating
point):

```
practice_percent = practice_minutes * 100 / total_minutes   (integer floor)
```

- **Denominator** = theory + practice minutes of every course that covers at
  least one graduation-required skill.
- **Numerator** = practice minutes of those same courses.
- A duplicate `(course, skill)` mapping is deduplicated and only counts once.

### Gap ordering

Gaps are stably sorted by **severity descending, then `skill_code` ascending**.
Severity is the number of distinct roles that transitively require the
uncovered skill.

## Built-in smart-manufacturing fixture

| Code | Role |
|------|------|
| `ROLE-SM-01` | Smart Manufacturing Technician |

| Code | Skill | Level |
|------|-------|-------|
| `PLC-L2` | PLC Programming Fundamentals | L2 |
| `PLC-L3` | PLC Systems Integration | L3 |

| Code | Course | Theory min | Practice min |
|------|--------|-----------|-------------|
| `COURSE-PLC-201` | PLC Programming 201 | 900 | 600 |
| `COURSE-LAB-220` | PLC Integration Lab 220 | 0 | 500 |

Graph: `ROLE-SM-01 → PLC-L3`, `PLC-L3 → PLC-L2`.

- **v1** — `COURSE-PLC-201` covers `PLC-L2`, `COURSE-LAB-220` covers `PLC-L3`.
  Practice ratio = 1100 / 2000 = **55 %**, no gaps.
- **v2** — derived from v1 with the `LAB-220 → PLC-L3` mapping removed.
  `PLC-L3` becomes an uncovered gap affecting `ROLE-SM-01`. Practice ratio
  drops to 600 / 1500 = **40 %**.

The in-memory backend is automatically seeded with both versions on startup.

## HTTP API

| Method | Path | Description |
|--------|------|-------------|
| GET | `/health` | Liveness probe |
| GET | `/openapi.json` | OpenAPI 3.1 specification |
| GET | `/api/versions` | List all versions |
| POST | `/api/versions` | Create a draft (validates graphs) |
| GET | `/api/versions/{id}` | Get a version |
| POST | `/api/versions/{id}/publish` | Publish a draft (atomic) |
| POST | `/api/versions/{id}/derive` | Derive a new draft from a published version |
| GET | `/api/versions/{id}/coverage` | Coverage report + gaps + practice ratio |
| GET | `/api/diff?from=&to=` | Compare two versions |

## Migrations

SQL migration files live in [`migrations/`](migrations/). When the PostgreSQL
backend starts, `sqlx::migrate!` runs any pending migrations automatically:

```sql
CREATE TABLE catalog_versions (
    id           TEXT PRIMARY KEY,
    label        TEXT NOT NULL UNIQUE,
    status       TEXT NOT NULL CHECK (status IN ('Draft', 'Published')),
    derived_from TEXT REFERENCES catalog_versions(id),
    created_at   TEXT NOT NULL,
    data         JSONB NOT NULL
);
```

The full catalog snapshot is stored in `data` (JSONB); `status` and `label` are
promoted to columns for querying and concurrency control. The publish operation
uses an atomic `UPDATE … WHERE status = 'Draft' RETURNING` so two concurrent
publishes cannot both succeed.

## Native verification commands

All four commands run without Docker:

```bash
# 1. Formatting check
cargo fmt --all -- --check

# 2. Lint (warnings denied)
cargo clippy --all-targets -- -D warnings

# 3. Tests (40 tests: 28 domain + 12 server, including 5000-node graph,
#    cycle detection, diamond deps, orphan skills, integer rounding,
#    and concurrent publish)
cargo test

# 4. Start the server (in-memory backend, seeded with fixtures)
cargo run --bin server
# → http://localhost:3000/health
# → http://localhost:3000/openapi.json
# → http://localhost:3000/api/versions
```

### Using PostgreSQL 16 (optional, native, no Docker)

```bash
# Assumes a local Postgres on port 5432.
createdb curriculum_skill_map
DATABASE_URL="postgres://localhost/curriculum_skill_map" cargo run --bin server
```

Migrations run automatically on startup and fixtures are seeded idempotently.

### Quick smoke test

```bash
cargo run --bin server &
sleep 1
curl -s http://localhost:3000/health                         # "ok"
curl -s http://localhost:3000/api/versions | python3 -m json.tool
```
