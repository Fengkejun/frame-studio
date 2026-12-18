use crate::workflow::{now, AppResult, Workflow};
use rusqlite::{params, Connection};

pub const CURRENT_SCHEMA_VERSION: u32 = 6;

pub fn migrate(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;",
    )
    .map_err(|e| format!("初始化数据库 PRAGMA 失败：{e}"))?;

    let mut version: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| format!("读取数据库版本失败：{e}"))?;

    if version < 3 {
        migrate_to_v3(conn)?;
        version = 3;
    }
    if version < 4 {
        migrate_to_v4(conn)?;
        version = 4;
    }
    if version < 5 {
        migrate_to_v5(conn)?;
        version = 5;
    }
    if version < 6 {
        migrate_to_v6(conn)?;
    }

    Ok(())
}

fn migrate_to_v3(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS workflows(id TEXT PRIMARY KEY, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS providers(id TEXT PRIMARY KEY, json TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, json TEXT NOT NULL, started_at INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS protected_secrets(id TEXT PRIMARY KEY, ciphertext BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS comfy_jobs(prompt_id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, shot_id TEXT NOT NULL, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS comfy_jobs_workflow_updated ON comfy_jobs(workflow_id, updated_at DESC);
         PRAGMA user_version=3;",
    )
    .map_err(|e| format!("迁移数据库到 v3 失败：{e}"))
}

fn migrate_to_v4(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            mode TEXT NOT NULL DEFAULT 'canvas',
            active_workflow_id TEXT NOT NULL,
            story_bible_json TEXT NOT NULL DEFAULT '{}',
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS characters (
            id TEXT PRIMARY KEY,
            project_id TEXT,
            name TEXT NOT NULL,
            tags_json TEXT NOT NULL DEFAULT '{}',
            visual_dna TEXT NOT NULL DEFAULT '',
            negative_dna TEXT NOT NULL DEFAULT '',
            lora_config_json TEXT NOT NULL DEFAULT '[]',
            voice_config_json TEXT NOT NULL DEFAULT '{}',
            default_state_id TEXT,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_characters_project ON characters(project_id, updated_at DESC);
         CREATE TABLE IF NOT EXISTS character_states (
            id TEXT PRIMARY KEY,
            character_id TEXT NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            outfit_prompt TEXT NOT NULL DEFAULT '',
            face_traits_json TEXT NOT NULL DEFAULT '{}',
            body_traits_json TEXT NOT NULL DEFAULT '{}',
            primary_asset_id TEXT,
            turnaround_asset_id TEXT,
            expression_grid_asset_id TEXT,
            face_anchor_asset_id TEXT,
            created_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_character_states_char ON character_states(character_id, created_at ASC);
         CREATE TABLE IF NOT EXISTS assets (
            id TEXT PRIMARY KEY,
            project_id TEXT,
            kind TEXT NOT NULL,
            category TEXT NOT NULL DEFAULT 'other',
            sha256 TEXT NOT NULL,
            rel_path TEXT NOT NULL,
            thumb_rel_path TEXT,
            mime_type TEXT NOT NULL,
            byte_size INTEGER NOT NULL,
            width INTEGER,
            height INTEGER,
            duration_ms INTEGER,
            rating INTEGER NOT NULL DEFAULT 0,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            tags_json TEXT NOT NULL DEFAULT '[]',
            metadata_json TEXT NOT NULL DEFAULT '{}',
            created_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_assets_project_kind ON assets(project_id, kind, created_at DESC);
         CREATE INDEX IF NOT EXISTS idx_assets_sha256 ON assets(sha256);",
    )
    .map_err(|e| format!("迁移数据库到 v4 失败：{e}"))?;

    // Backfill existing v3 workflows into projects so no existing work is orphaned.
    let mut stmt = conn
        .prepare("SELECT id, json, updated_at FROM workflows")
        .map_err(|e| format!("读取旧工作流以回填项目失败：{e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut backfills = Vec::new();
    for row in rows {
        let (wf_id, json, updated_at) = row.map_err(|e| e.to_string())?;
        let name = serde_json::from_str::<Workflow>(&json)
            .map(|wf| wf.name)
            .unwrap_or_else(|_| "未命名项目".into());
        backfills.push((wf_id, name, updated_at));
    }
    drop(stmt);

    for (wf_id, name, updated_at) in backfills {
        let ts = if updated_at > 0 {
            updated_at
        } else {
            now() as i64
        };
        conn.execute(
            "INSERT OR IGNORE INTO projects(id, name, mode, active_workflow_id, story_bible_json, created_at, updated_at)
             VALUES (?1, ?2, 'canvas', ?3, '{}', ?4, ?5)",
            params![wf_id, name, wf_id, ts, ts],
        )
        .map_err(|e| format!("回填项目记录失败：{e}"))?;
    }

    conn.execute_batch("PRAGMA user_version=4;")
        .map_err(|e| format!("更新数据库版本到 v4 失败：{e}"))
}

fn migrate_to_v5(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS comfy_templates (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            category TEXT NOT NULL,
            engine_kind TEXT NOT NULL DEFAULT 'comfyui',
            vram_tier TEXT NOT NULL DEFAULT '12gb',
            slots_schema_json TEXT NOT NULL,
            workflow_json TEXT NOT NULL,
            is_builtin INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS jobs (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            workflow_id TEXT NOT NULL,
            node_id TEXT,
            shot_id TEXT,
            kind TEXT NOT NULL,
            external_id TEXT,
            status TEXT NOT NULL,
            progress REAL NOT NULL DEFAULT 0.0,
            stage_message TEXT NOT NULL DEFAULT '',
            input_snapshot_json TEXT NOT NULL,
            output_asset_ids_json TEXT NOT NULL DEFAULT '[]',
            error_message TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            finished_at INTEGER
         );
         CREATE INDEX IF NOT EXISTS idx_jobs_project_status ON jobs(project_id, status, updated_at DESC);
         CREATE TABLE IF NOT EXISTS skills (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL,
            category TEXT NOT NULL,
            cover_asset_id TEXT,
            manifest_json TEXT NOT NULL,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            is_builtin INTEGER NOT NULL DEFAULT 0,
            last_used_at INTEGER,
            updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS toolbox_macros (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            subgraph_json TEXT NOT NULL,
            created_at INTEGER NOT NULL
         );
         PRAGMA user_version=5;",
    )
    .map_err(|e| format!("迁移数据库到 v5 失败：{e}"))
}

fn migrate_to_v6(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_sessions (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            title TEXT NOT NULL,
            messages_json TEXT NOT NULL DEFAULT '[]',
            tool_logs_json TEXT NOT NULL DEFAULT '[]',
            updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_agent_sessions_project ON agent_sessions(project_id, updated_at DESC);
         CREATE TABLE IF NOT EXISTS timelines (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL UNIQUE,
            fps INTEGER NOT NULL DEFAULT 24,
            width INTEGER NOT NULL DEFAULT 1920,
            height INTEGER NOT NULL DEFAULT 1080,
            tracks_json TEXT NOT NULL DEFAULT '[]',
            updated_at INTEGER NOT NULL
         );
         PRAGMA user_version=6;",
    )
    .map_err(|e| format!("迁移数据库到 v6 失败：{e}"))
}
