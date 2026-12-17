WITH bounds AS (
    SELECT $1::text::date AS from_date, $2::text::date AS to_date,
           statement_timestamp() AS as_of
    WHERE $2::text::date - $1::text::date BETWEEN 1 AND 42
), entries AS (
    SELECT t.id AS source_id, t.title, t.status, t.deadline AS date,
           CASE WHEN t.parent_id IS NULL THEN 'task' ELSE 'subtask' END AS record_type,
           CASE WHEN t.parent_id IS NULL THEN 'task_deadline' ELSE 'subtask_deadline' END AS kind,
           task_is_overdue(t.status, t.deadline, b.as_of) AS overdue,
           t.parent_id, t.project_id, t.milestone_id
    FROM tasks t CROSS JOIN bounds b
    WHERE t.deadline >= b.from_date AND t.deadline < b.to_date

    UNION ALL

    SELECT p.id, p.title, p.status, p.start_date, 'project', 'project_start',
           false, NULL, p.id, NULL
    FROM projects p CROSS JOIN bounds b
    WHERE p.start_date >= b.from_date AND p.start_date < b.to_date

    UNION ALL

    SELECT p.id, p.title, p.status, p.deadline, 'project', 'project_deadline',
           project_is_overdue(p.status, p.deadline, b.as_of), NULL, p.id, NULL
    FROM projects p CROSS JOIN bounds b
    WHERE p.deadline >= b.from_date AND p.deadline < b.to_date

    UNION ALL

    SELECT m.id, m.title, m.status, m.deadline, 'milestone', 'milestone_deadline',
           project_is_overdue(m.status, m.deadline, b.as_of), NULL, m.project_id, m.id
    FROM project_milestones m CROSS JOIN bounds b
    WHERE m.deadline >= b.from_date AND m.deadline < b.to_date

    UNION ALL

    SELECT c.id,c.title,c.status,(d.day)::date,'change','change_window',false,NULL,NULL,NULL
    FROM changes c CROSS JOIN bounds b
    CROSS JOIN LATERAL generate_series(
        greatest(b.from_date,(c.planned_start AT TIME ZONE 'Asia/Manila')::date)::timestamp,
        least(b.to_date-1,((c.planned_end-interval '1 microsecond') AT TIME ZONE 'Asia/Manila')::date)::timestamp,
        interval '1 day') d(day)
    WHERE c.status IN ('planned','in_progress','completed','failed','rolled_back','cancelled')
      AND c.planned_start < (b.to_date::timestamp AT TIME ZONE 'Asia/Manila')
      AND c.planned_end > (b.from_date::timestamp AT TIME ZONE 'Asia/Manila')
), page AS (
    SELECT e.* FROM entries e
    WHERE ($3::text IS NULL OR e.record_type = $3)
      AND CASE $4::text
          WHEN 'active_or_completed' THEN e.status <> 'cancelled'
          WHEN 'active' THEN e.status NOT IN ('done', 'completed', 'cancelled', 'failed', 'rolled_back')
          WHEN 'completed' THEN e.status IN ('done', 'completed')
          WHEN 'cancelled' THEN e.status = 'cancelled'
          ELSE true
      END
      AND CASE
          WHEN $5::bigint IS NULL THEN true
          WHEN e.record_type IN ('task', 'subtask') THEN
              EXISTS (SELECT 1 FROM task_assignments a
                      WHERE a.task_id = e.source_id AND ($5 = 0 OR a.user_id = $5)) <> ($5 = 0)
          WHEN e.record_type='change' THEN
              EXISTS (SELECT 1 FROM service_assignments a
                      WHERE a.change_id=e.source_id AND ($5=0 OR a.user_id=$5)) <> ($5=0)
          ELSE
              EXISTS (SELECT 1 FROM project_assignments a
                      WHERE a.project_id = e.project_id AND ($5 = 0 OR a.user_id = $5)) <> ($5 = 0)
      END
      AND ($6::text IS NULL OR (e.date, e.kind COLLATE "C", e.source_id) > ($6::text::date, $7::text, $8::bigint))
    ORDER BY e.date, e.kind COLLATE "C", e.source_id
    LIMIT $9::bigint
)
SELECT jsonb_build_object(
    'valid_range', EXISTS (SELECT 1 FROM bounds),
    'today', (statement_timestamp() AT TIME ZONE 'Asia/Manila')::date,
    'items', COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'id', e.kind || ':' || e.source_id || CASE WHEN e.record_type='change' THEN ':'||e.date ELSE '' END,
            'record_type', e.record_type, 'kind', e.kind, 'date', e.date,
            'source_id', e.source_id, 'title', e.title, 'status', e.status, 'overdue', e.overdue,
            'project_id', p.id, 'project_title', p.title,
            'milestone_id', m.id, 'milestone_title', m.title,
            'starts_at',c.planned_start,'ends_at',c.planned_end
        ) ORDER BY e.date, e.kind COLLATE "C", e.source_id)
        FROM page e
        LEFT JOIN tasks parent ON parent.id = e.parent_id
        LEFT JOIN projects p ON p.id = COALESCE(e.project_id, parent.project_id)
        LEFT JOIN project_milestones m ON m.id = COALESCE(e.milestone_id, parent.milestone_id)
        LEFT JOIN changes c ON e.record_type='change' AND c.id=e.source_id
    ), '[]'::jsonb)
)::text
