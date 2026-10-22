//! History organization, separate from worker-owned generation state.
use super::*;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Metadata {
    pub title: Option<String>,
    pub pinned: bool,
    pub archived_at: Option<u64>,
    pub deleted_at: Option<u64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Rename,
    Pin,
    Unpin,
    Archive,
    Unarchive,
    Trash,
    Restore,
}

pub(super) fn attach(state: &WorkflowState, mut session: Session) -> AppResult<Session> {
    // The canonical entry always wins over a potentially stale worker snapshot.
    session.history = read(state, &format!("agent-history:{}", session.id))?.unwrap_or_default();
    Ok(session)
}

pub(super) fn ensure_open(session: &Session) -> AppResult<()> {
    if session.history.deleted_at.is_some() || session.history.archived_at.is_some() {
        return Err("请先恢复此创作记录，再继续制作或修改".into());
    }
    Ok(())
}

fn apply(
    session: &mut Session,
    action: Action,
    title: Option<String>,
    active: bool,
) -> AppResult<()> {
    if matches!(action, Action::Archive | Action::Trash)
        && (active || matches!(session.status.as_str(), "running" | "stopping"))
    {
        return Err("此创作正在执行，请先停止并等待结束，再归档或删除".into());
    }
    let meta = &mut session.history;
    if meta.deleted_at.is_some() && !matches!(action, Action::Restore) {
        return Err("请先从最近删除中恢复此创作记录".into());
    }
    match action {
        Action::Rename => {
            let title = title.unwrap_or_default().trim().to_owned();
            if title.is_empty() || title.chars().count() > 80 || title.chars().any(char::is_control)
            {
                return Err("创作名称须为 1–80 字，且不能包含换行或控制字符".into());
            }
            meta.title = Some(title);
        }
        Action::Pin => meta.pinned = true,
        Action::Unpin => meta.pinned = false,
        Action::Archive => meta.archived_at = meta.archived_at.or(Some(now())),
        Action::Unarchive => meta.archived_at = None,
        Action::Trash => meta.deleted_at = Some(now()),
        // Restore to the previous category, including its archive and pin state.
        Action::Restore => meta.deleted_at = None,
    }
    Ok(())
}

#[tauri::command]
pub fn update_agent_history(
    state: tauri::State<WorkflowState>,
    id: String,
    action: Action,
    title: Option<String>,
) -> AppResult<Session> {
    // Serialize against start/resume and other metadata edits, not network calls.
    let active = ACTIVE.lock().map_err(|_| "Agent 任务锁不可用")?;
    let mut session = get_agent_session(state.clone(), id)?;
    let is_active = active.as_ref().is_some_and(|(id, _)| *id == session.id);
    apply(&mut session, action, title, is_active)?;
    put(
        &state,
        &format!("agent-history:{}", session.id),
        &session.history,
    )?;
    Ok(session)
}

#[tauri::command]
pub fn purge_agent_history(
    state: tauri::State<WorkflowState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    // A new revision can still be reading its parent's session. Hold the same
    // lock used by start/resume until deletion has committed.
    let active = ACTIVE.lock().map_err(|_| "Agent 任务锁不可用")?;
    purge(&state, &id, confirmed, active.is_some())
}

fn purge(state: &WorkflowState, id: &str, confirmed: bool, active: bool) -> AppResult<()> {
    batch(state, &[id.into()], BatchAction::Purge, confirmed, active).map(|_| ())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchAction {
    Restore,
    Purge,
}

#[tauri::command]
pub fn batch_agent_history(
    state: tauri::State<WorkflowState>,
    ids: Vec<String>,
    action: BatchAction,
    confirmed: bool,
) -> AppResult<Vec<String>> {
    let active = ACTIVE.lock().map_err(|_| "Agent 任务锁不可用")?;
    batch(&state, &ids, action, confirmed, active.is_some())
}

fn batch(
    state: &WorkflowState,
    ids: &[String],
    action: BatchAction,
    confirmed: bool,
    active: bool,
) -> AppResult<Vec<String>> {
    if !confirmed {
        return Err("请确认本次历史批量操作；彻底删除无法恢复".into());
    }
    if active && matches!(action, BatchAction::Purge) {
        return Err("Agent 正在制作，请等待结束或停止后再彻底删除".into());
    }
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    if ids.is_empty() || ids.len() > 10000 || unique.len() != ids.len() {
        return Err("请选择 1–10000 条不重复的创作记录".into());
    }
    let mut db = state.store.db()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    for id in ids {
        let task_key = format!("agent-task:{id}");
        let history_key = format!("agent-history:{id}");
        let raw: Option<String> = tx
            .query_row(
                "SELECT json FROM media_settings WHERE id=?1",
                [&task_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let session: Session =
            serde_json::from_str(&raw.ok_or("创作会话不存在")?).map_err(|_| "Agent 会话损坏")?;
        if matches!(session.status.as_str(), "running" | "stopping") {
            return Err("此创作正在执行，请先停止并等待结束".into());
        }
        let raw: Option<String> = tx
            .query_row(
                "SELECT json FROM media_settings WHERE id=?1",
                [&history_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut meta: Metadata = raw
            .map(|raw| serde_json::from_str(&raw))
            .transpose()
            .map_err(|_| "创作历史格式无效")?
            .unwrap_or_default();
        if meta.deleted_at.is_none() {
            return Err("仅可彻底删除“最近删除”中的记录，请先移入最近删除".into());
        }
        // Only these two exact keys belong to history. Workflows, media jobs and
        // assets have independent lifetimes, including references from revisions.
        match action {
            BatchAction::Purge => {
                tx.execute(
                    "DELETE FROM media_settings WHERE id IN (?1,?2)",
                    params![task_key, history_key],
                )
                .map_err(|e| e.to_string())?;
            }
            BatchAction::Restore => {
                meta.deleted_at = None;
                tx.execute(
                    "UPDATE media_settings SET json=?1 WHERE id=?2",
                    params![
                        serde_json::to_string(&meta).map_err(|e| e.to_string())?,
                        history_key
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(ids.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_restore_preserves_categories_and_purge_is_atomic() {
        let state = super::super::tests::fixture_state();
        let (_, mut session) = super::super::tests::fixture();
        session.status = "paused".into();
        for id in ["one", "two"] {
            session.id = id.into();
            save(&state, &mut session).unwrap();
            put(
                &state,
                &format!("agent-history:{id}"),
                &Metadata {
                    pinned: true,
                    title: Some(id.into()),
                    archived_at: Some(1),
                    deleted_at: Some(2),
                },
            )
            .unwrap();
        }
        let ids = vec!["one".into(), "two".into()];
        assert!(batch(
            &state,
            &["one".into(), "missing".into()],
            BatchAction::Purge,
            true,
            false
        )
        .is_err());
        assert_eq!(sessions(&state).unwrap().len(), 2);
        batch(&state, &ids, BatchAction::Restore, true, false).unwrap();
        for s in sessions(&state).unwrap() {
            assert!(s.history.deleted_at.is_none());
            assert!(s.history.pinned);
            assert_eq!(s.history.archived_at, Some(1));
        }
        assert!(batch(&state, &ids, BatchAction::Purge, true, false).is_err());
        for id in &ids {
            put(
                &state,
                &format!("agent-history:{id}"),
                &Metadata {
                    deleted_at: Some(2),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        assert!(batch(&state, &ids, BatchAction::Purge, false, false).is_err());
        assert!(batch(&state, &ids, BatchAction::Purge, true, true).is_err());
        assert!(batch(
            &state,
            &["one".into(), "one".into()],
            BatchAction::Purge,
            true,
            false
        )
        .is_err());
        batch(&state, &ids, BatchAction::Purge, true, false).unwrap();
        assert!(sessions(&state).unwrap().is_empty());
    }

    #[test]
    fn purge_requires_trash_confirmation_and_idle_agent_and_preserves_projects() {
        let state = super::super::tests::fixture_state();
        let (plan, mut session) = super::super::tests::fixture();
        session.status = "paused".into();
        save(&state, &mut session).unwrap();
        let workflow = make_workflow(&session, &plan);
        state.store.save_workflow(&workflow).unwrap();
        put(&state, "agent-config", &session.request.config).unwrap();
        let mut other = session.clone();
        other.id = "session-other".into();
        other.request.parent_id = Some(session.id.clone());
        save(&state, &mut other).unwrap();
        state
            .store
            .db()
            .unwrap()
            .execute_batch(
                "INSERT INTO video_jobs VALUES ('job','workflow','{}',1);
             INSERT INTO video_assets VALUES ('asset','{}',1);",
            )
            .unwrap();
        assert!(purge(&state, &session.id, true, false)
            .unwrap_err()
            .contains("最近删除"));
        apply(&mut session, Action::Trash, None, false).unwrap();
        put(&state, "agent-history:session", &session.history).unwrap();
        assert!(purge(&state, &session.id, false, false).is_err());
        assert!(purge(&state, &session.id, true, true).is_err());
        for status in ["running", "stopping"] {
            session.status = status.into();
            save(&state, &mut session).unwrap();
            assert!(purge(&state, &session.id, true, false).is_err());
        }
        session.status = "paused".into();
        save(&state, &mut session).unwrap();
        // A restored record must be rejected even when the caller saw trash.
        put(&state, "agent-history:session", &Metadata::default()).unwrap();
        assert!(purge(&state, &session.id, true, false).is_err());
        put(&state, "agent-history:session", &session.history).unwrap();
        purge(&state, &session.id, true, false).unwrap();
        assert!(read::<Session>(&state, "agent-task:session")
            .unwrap()
            .is_none());
        assert!(read::<Metadata>(&state, "agent-history:session")
            .unwrap()
            .is_none());
        assert_eq!(sessions(&state).unwrap().len(), 1);
        assert_eq!(sessions(&state).unwrap()[0].id, other.id);
        assert!(read::<Config>(&state, "agent-config").unwrap().is_some());
        assert_eq!(
            serde_json::to_value(state.store.workflows().unwrap()).unwrap(),
            json!([workflow])
        );
        let count: i64 = state
            .store
            .db()
            .unwrap()
            .query_row(
                "SELECT (SELECT count(*) FROM video_jobs)+(SELECT count(*) FROM video_assets)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
        assert!(purge(&state, &session.id, true, false).is_err());
    }

    #[test]
    fn purge_rolls_back_both_records_when_database_delete_fails() {
        let state = super::super::tests::fixture_state();
        let (_, mut session) = super::super::tests::fixture();
        session.status = "paused".into();
        apply(&mut session, Action::Trash, None, false).unwrap();
        save(&state, &mut session).unwrap();
        put(&state, "agent-history:session", &session.history).unwrap();
        state.store.db().unwrap().execute_batch(
            "CREATE TRIGGER reject_history_delete BEFORE DELETE ON media_settings
             WHEN OLD.id='agent-task:session' BEGIN SELECT RAISE(ABORT, 'test delete failure'); END;",
        ).unwrap();
        assert!(purge(&state, &session.id, true, false).is_err());
        assert!(read::<Session>(&state, "agent-task:session")
            .unwrap()
            .is_some());
        assert!(read::<Metadata>(&state, "agent-history:session")
            .unwrap()
            .unwrap()
            .deleted_at
            .is_some());
    }

    #[test]
    fn legacy_history_defaults_and_invalid_names_are_rejected() {
        let (_, mut session) = super::super::tests::fixture();
        let mut legacy = serde_json::to_value(&session).unwrap();
        legacy.as_object_mut().unwrap().remove("history");
        let old: Session = serde_json::from_value(legacy).unwrap();
        assert!(old.history.title.is_none());
        assert!(old.history.deleted_at.is_none());
        for name in [" ".into(), "a\nb".into(), "猫".repeat(81)] {
            assert!(apply(&mut session, Action::Rename, Some(name), false).is_err());
        }
        apply(
            &mut session,
            Action::Rename,
            Some("  中文新名称  ".into()),
            false,
        )
        .unwrap();
        assert_eq!(session.history.title.as_deref(), Some("中文新名称"));
        assert_eq!(session.request.goal, "创作短片");
    }

    #[test]
    fn trash_and_archive_are_reversible_and_preserve_production() {
        let (_, mut session) = super::super::tests::fixture();
        session.status = "paused".into();
        session.video_job_id = Some("original-video-job".into());
        let original = serde_json::to_value(&session).unwrap();
        apply(&mut session, Action::Pin, None, false).unwrap();
        apply(&mut session, Action::Archive, None, false).unwrap();
        apply(&mut session, Action::Trash, None, false).unwrap();
        assert!(ensure_open(&session).is_err());
        assert!(apply(&mut session, Action::Rename, Some("no".into()), false).is_err());
        apply(&mut session, Action::Restore, None, false).unwrap();
        assert!(session.history.archived_at.is_some());
        assert!(session.history.pinned);
        assert!(ensure_open(&session).is_err());
        apply(&mut session, Action::Unarchive, None, false).unwrap();
        apply(&mut session, Action::Unpin, None, false).unwrap();
        assert!(ensure_open(&session).is_ok());
        assert_eq!(serde_json::to_value(&session).unwrap(), original);
    }

    #[test]
    fn executing_and_stopping_sessions_cannot_be_hidden() {
        let (_, mut session) = super::super::tests::fixture();
        for status in ["running", "stopping", "paused"] {
            session.status = status.into();
            for action in [Action::Trash, Action::Archive] {
                assert!(apply(&mut session, action, None, status == "paused").is_err());
            }
        }
        apply(&mut session, Action::Pin, None, true).unwrap();
        apply(
            &mut session,
            Action::Rename,
            Some("运行中重命名".into()),
            true,
        )
        .unwrap();
    }

    #[test]
    fn worker_snapshots_do_not_overwrite_canonical_history() {
        let (_, mut session) = super::super::tests::fixture();
        let state = WorkflowState {
            store: Store::open(std::path::Path::new(":memory:")).unwrap(),
            active: Mutex::new(None),
            media_active: Mutex::new(None),
            video_active: Mutex::new(HashMap::new()),
            export_active: Mutex::new(None),
            speech_active: Mutex::new(None),
            transcription_active: Mutex::new(None),
            model_pull: Mutex::new(None),
            comfy_download: Mutex::new(None),
            directory: std::path::PathBuf::new(),
        };
        let meta = Metadata {
            title: Some("我的作品".into()),
            pinned: true,
            ..Default::default()
        };
        put(&state, "agent-history:session", &meta).unwrap();
        // A background writer still owns a stale copy with default metadata.
        save(&state, &mut session).unwrap();
        let loaded = attach(&state, session).unwrap();
        assert_eq!(loaded.history.title.as_deref(), Some("我的作品"));
        assert!(loaded.history.pinned);
        let listed = sessions(&state).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].history.title.as_deref(), Some("我的作品"));
    }
}
