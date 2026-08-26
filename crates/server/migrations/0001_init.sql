-- 版本化课程能力映射：初始 schema（PostgreSQL 16）。
-- 一个 catalog_version 是不可变快照；所有子表以 (version, code) 为主键并级联删除。

CREATE TABLE catalog_versions (
    version       TEXT PRIMARY KEY,
    status        TEXT NOT NULL CHECK (status IN ('draft', 'published')),
    derived_from  TEXT REFERENCES catalog_versions (version),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    published_at  TIMESTAMPTZ
);

CREATE TABLE roles (
    version     TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    code        TEXT NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (version, code)
);

CREATE TABLE skills (
    version TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    code    TEXT NOT NULL,
    name    TEXT NOT NULL,
    level   INTEGER NOT NULL CHECK (level BETWEEN 1 AND 4),
    PRIMARY KEY (version, code)
);

CREATE TABLE role_skills (
    version    TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    role_code  TEXT NOT NULL,
    skill_code TEXT NOT NULL,
    PRIMARY KEY (version, role_code, skill_code),
    FOREIGN KEY (version, role_code) REFERENCES roles (version, code) ON DELETE CASCADE,
    FOREIGN KEY (version, skill_code) REFERENCES skills (version, code) ON DELETE CASCADE
);

CREATE TABLE skill_deps (
    version       TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    skill_code    TEXT NOT NULL,
    requires_code TEXT NOT NULL,
    PRIMARY KEY (version, skill_code, requires_code),
    FOREIGN KEY (version, skill_code) REFERENCES skills (version, code) ON DELETE CASCADE,
    FOREIGN KEY (version, requires_code) REFERENCES skills (version, code) ON DELETE CASCADE
);

CREATE TABLE courses (
    version          TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    code             TEXT NOT NULL,
    name             TEXT NOT NULL,
    theory_minutes   INTEGER NOT NULL CHECK (theory_minutes >= 0),
    practice_minutes INTEGER NOT NULL CHECK (practice_minutes >= 0),
    PRIMARY KEY (version, code)
);

CREATE TABLE course_outcomes (
    version     TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    course_code TEXT NOT NULL,
    skill_code  TEXT NOT NULL,
    PRIMARY KEY (version, course_code, skill_code),
    FOREIGN KEY (version, course_code) REFERENCES courses (version, code) ON DELETE CASCADE,
    FOREIGN KEY (version, skill_code) REFERENCES skills (version, code) ON DELETE CASCADE
);

CREATE TABLE prereqs (
    version       TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    course_code   TEXT NOT NULL,
    requires_code TEXT NOT NULL,
    PRIMARY KEY (version, course_code, requires_code),
    FOREIGN KEY (version, course_code) REFERENCES courses (version, code) ON DELETE CASCADE,
    FOREIGN KEY (version, requires_code) REFERENCES courses (version, code) ON DELETE CASCADE
);

CREATE TABLE standards (
    version TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    code    TEXT NOT NULL,
    name    TEXT NOT NULL,
    PRIMARY KEY (version, code)
);

CREATE TABLE standard_skills (
    version       TEXT NOT NULL REFERENCES catalog_versions (version) ON DELETE CASCADE,
    standard_code TEXT NOT NULL,
    skill_code    TEXT NOT NULL,
    PRIMARY KEY (version, standard_code, skill_code),
    FOREIGN KEY (version, standard_code) REFERENCES standards (version, code) ON DELETE CASCADE,
    FOREIGN KEY (version, skill_code) REFERENCES skills (version, code) ON DELETE CASCADE
);

-- 并发发布的原子性由应用层的
--   UPDATE catalog_versions SET status='published' WHERE version=$1 AND status='draft'
-- 这一 compare-and-set 语句保证（两个并发事务只有一个能影响 1 行）。
