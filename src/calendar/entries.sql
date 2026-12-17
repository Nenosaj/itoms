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
      AND NOT EXISTS (SELECT 1 FROM maintenance_occurrences o WHERE o.task_id=t.id)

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

    UNION ALL

    SELECT f.id,f.title,f.status,f.deadline,'finding','remediation_deadline',
           f.status NOT IN ('resolved','closed','cancelled') AND f.deadline < (b.as_of AT TIME ZONE 'Asia/Manila')::date,
           NULL,NULL,NULL
    FROM findings f CROSS JOIN bounds b
    WHERE f.deadline >= b.from_date AND f.deadline < b.to_date

    UNION ALL

    SELECT r.id,r.title,r.status,d.day,'risk',d.kind,
           r.status NOT IN ('closed','cancelled') AND d.day < (b.as_of AT TIME ZONE 'Asia/Manila')::date,
           NULL,NULL,NULL
    FROM risks r CROSS JOIN bounds b
    CROSS JOIN LATERAL (VALUES (r.deadline,'treatment_deadline'),(r.review_date,'risk_review')) d(day,kind)
    WHERE d.day >= b.from_date AND d.day < b.to_date

    UNION ALL

    SELECT t.id,t.title,t.status,t.deadline,'maintenance_task','maintenance_occurrence',
           task_is_overdue(t.status,t.deadline,b.as_of),NULL,NULL,NULL
    FROM maintenance_occurrences o JOIN tasks t ON t.id=o.task_id CROSS JOIN bounds b
    WHERE t.deadline>=b.from_date AND t.deadline<b.to_date

    UNION ALL

    SELECT s.id,s.title,'planned',f.scheduled_date,'maintenance_schedule','maintenance_schedule',
           false,NULL,NULL,NULL
    FROM bounds b CROSS JOIN LATERAL maintenance_future(b.from_date,b.to_date) f
    JOIN maintenance_schedule_display s ON s.id=f.schedule_id
), page AS (
    SELECT e.* FROM entries e
    WHERE ($3::text IS NULL OR e.record_type = $3 OR ($3='maintenance_schedule' AND e.record_type='maintenance_task'))
      AND CASE $4::text
          WHEN 'active_or_completed' THEN e.status <> 'cancelled'
          WHEN 'active' THEN e.status NOT IN ('done', 'completed', 'cancelled', 'failed', 'rolled_back', 'resolved', 'closed')
          WHEN 'completed' THEN e.status IN ('done', 'completed', 'resolved', 'closed')
          WHEN 'cancelled' THEN e.status = 'cancelled'
          ELSE true
      END
      AND CASE
          WHEN $5::bigint IS NULL THEN true
          WHEN e.record_type IN ('task', 'subtask','maintenance_task') THEN
              EXISTS (SELECT 1 FROM task_assignments a
                      WHERE a.task_id = e.source_id AND ($5 = 0 OR a.user_id = $5)) <> ($5 = 0)
          WHEN e.record_type='change' THEN
              EXISTS (SELECT 1 FROM service_assignments a
                      WHERE a.change_id=e.source_id AND ($5=0 OR a.user_id=$5)) <> ($5=0)
          WHEN e.record_type IN ('finding','risk') THEN
              EXISTS (SELECT 1 FROM service_assignments a
                      WHERE (CASE WHEN e.record_type='finding' THEN a.finding_id ELSE a.risk_id END)=e.source_id
                      AND ($5=0 OR a.user_id=$5)) <> ($5=0)
          WHEN e.record_type='maintenance_schedule' THEN
              EXISTS (SELECT 1 FROM maintenance_schedule_display s
                      WHERE s.id=e.source_id AND (CASE WHEN $5=0 THEN cardinality(s.assignee_ids)=0 ELSE $5=ANY(s.assignee_ids) END))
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
            'id', e.kind || ':' || e.source_id || CASE WHEN e.record_type IN ('change','maintenance_schedule') THEN ':'||e.date ELSE '' END,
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
