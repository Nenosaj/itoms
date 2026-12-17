WITH clock AS (
    SELECT statement_timestamp() AS as_of,
           (statement_timestamp() AT TIME ZONE 'Asia/Manila')::date AS today
), bounds AS (
    SELECT *, ((today - 6)::timestamp AT TIME ZONE 'Asia/Manila') AS recent_from
    FROM clock
), sections AS (
    SELECT name FROM unnest(CASE WHEN $1::bigint IS NULL THEN
        ARRAY['tickets','tasks','subtasks','blocked_tasks','blocked_subtasks','projects','overdue','upcoming','activity','accomplishments','problems','scheduled_changes','reviews',
              'findings','risks','elevated_risks','remediation_overdue','risk_reviews',
              'maintenance_upcoming','maintenance_overdue','maintenance_completed']
    ELSE ARRAY['tickets','tasks','subtasks','blocked_tasks','blocked_subtasks','projects','milestones','overdue','due_today','upcoming','contributions','problems','changes','reviews',
              'findings','risks','risk_reviews','maintenance_upcoming','maintenance_overdue'] END) AS names(name)
    WHERE $2::text IS NULL OR name=$2
), tickets_in_scope AS (
    SELECT t.id, t.title, 'IT-' || lpad(t.id::text, greatest(6, length(t.id::text)), '0') AS reference,
           t.status, t.priority, t.updated_at
    FROM tickets t
    WHERE $2::text IS NULL AND t.status IN ('open','in_progress','pending','reopened')
      AND ($1::bigint IS NULL OR EXISTS (SELECT 1 FROM ticket_assignments a WHERE a.ticket_id=t.id AND a.user_id=$1))
), tasks_in_scope AS (
    SELECT t.id, t.title, t.status, t.priority, t.deadline,
           CASE WHEN t.parent_id IS NULL THEN 'task' ELSE 'subtask' END AS record_type,
           r.blocked, task_is_overdue(t.status,t.deadline,b.as_of) AS overdue
    FROM tasks t JOIN task_relationship_state r USING (id) CROSS JOIN bounds b
    WHERE ($2::text IS NULL OR $2 IN ('overdue','due_today','upcoming'))
      AND t.status IN ('open','in_progress','on_hold')
      AND ($1::bigint IS NULL OR EXISTS (SELECT 1 FROM task_assignments a WHERE a.task_id=t.id AND a.user_id=$1))
), projects_in_scope AS (
    SELECT p.id, p.title, 'PRJ-' || lpad(p.id::text, greatest(6, length(p.id::text)), '0') AS reference,
           p.status, p.priority, p.deadline, project_is_overdue(p.status,p.deadline,b.as_of) AS overdue
    FROM projects p CROSS JOIN bounds b
    WHERE ($2::text IS NULL OR $2 IN ('overdue','due_today','upcoming','milestones'))
      AND p.status IN ('planned','in_progress','on_hold')
      AND ($1::bigint IS NULL OR EXISTS (SELECT 1 FROM project_assignments a WHERE a.project_id=p.id AND a.user_id=$1))
), work AS (
    SELECT 'ticket' AS record_type,t.id,t.title,t.reference,t.status,t.priority::text AS priority,
           NULL::date AS deadline,false AS blocked,false AS overdue,NULL::bigint AS project_id,
           t.priority::int AS rank,-(extract(epoch FROM t.updated_at)*1000000)::bigint AS sort_key
    FROM tickets_in_scope t
    UNION ALL
    SELECT t.record_type,t.id,t.title,NULL,t.status,t.priority,t.deadline,t.blocked,t.overdue,NULL,
           array_position(ARRAY['urgent','high','medium','low'], t.priority), coalesce(t.deadline - DATE '2000-01-01',2147483647)::bigint
    FROM tasks_in_scope t
    UNION ALL
    SELECT 'project',p.id,p.title,p.reference,p.status,p.priority,p.deadline,false,p.overdue,p.id,
           array_position(ARRAY['urgent','high','medium','low'], p.priority), coalesce(p.deadline - DATE '2000-01-01',2147483647)::bigint
    FROM projects_in_scope p
    UNION ALL
    SELECT 'milestone',m.id,m.title,NULL,m.status,NULL,m.deadline,false,project_is_overdue(m.status,m.deadline,b.as_of),p.id,
           0,coalesce(m.deadline - DATE '2000-01-01',2147483647)::bigint
    FROM project_milestones m JOIN projects_in_scope p ON p.id=m.project_id CROSS JOIN bounds b
    WHERE m.status IN ('planned','in_progress') AND ($1::bigint IS NOT NULL OR m.deadline IS NOT NULL)
), actions AS (
    SELECT 'ticket' AS record_type,t.id,t.title,t.status,NULL::bigint AS project_id,a.id AS row_id,a.actor_id,a.kind AS action,a.occurred_at
    FROM ticket_activity a JOIN tickets t ON t.id=a.ticket_id CROSS JOIN bounds b
    WHERE a.occurred_at BETWEEN b.recent_from AND b.as_of AND (
        ($1::bigint IS NULL AND ($2::text IS NULL OR $2='activity') AND a.kind<>'resolved') OR
        ($1=a.actor_id AND ($2::text IS NULL OR $2='contributions') AND a.kind IN ('work_update','resolved')))
    UNION ALL
    SELECT CASE WHEN t.parent_id IS NULL THEN 'task' ELSE 'subtask' END,t.id,t.title,t.status,NULL,a.id,a.actor_id,a.event,a.occurred_at
    FROM task_activity a JOIN tasks t ON t.id=a.task_id CROSS JOIN bounds b
    WHERE a.occurred_at BETWEEN b.recent_from AND b.as_of AND (
        ($1::bigint IS NULL AND ($2::text IS NULL OR $2='activity') AND a.event<>'subtask_added') OR
        ($1=a.actor_id AND ($2::text IS NULL OR $2='contributions') AND a.event='completed'))
    UNION ALL
    SELECT CASE WHEN m.id IS NULL THEN 'project' ELSE 'milestone' END,coalesce(m.id,p.id),coalesce(m.title,p.title),
           coalesce(m.status,p.status),p.id,a.id,a.actor_id,a.event,a.occurred_at
    FROM project_activity a JOIN projects p ON p.id=a.project_id LEFT JOIN project_milestones m ON m.id=a.milestone_id CROSS JOIN bounds b
    WHERE a.occurred_at BETWEEN b.recent_from AND b.as_of AND (
        ($1::bigint IS NULL AND ($2::text IS NULL OR $2='activity') AND a.event<>'task_membership_changed') OR
        ($1=a.actor_id AND ($2::text IS NULL OR $2='contributions') AND a.event='completed'))
    UNION ALL
    SELECT c.kind,c.id,c.title,c.status,NULL,a.id,a.actor_id,a.event,a.occurred_at
    FROM service_activity a JOIN service_catalog c
      ON (c.kind='finding' AND c.id=a.finding_id) OR (c.kind='risk' AND c.id=a.risk_id)
    CROSS JOIN bounds b
    WHERE a.occurred_at BETWEEN b.recent_from AND b.as_of AND (
        ($1::bigint IS NULL AND ($2::text IS NULL OR $2='activity') AND a.event NOT IN ('linked','unlinked')) OR
        ($1=a.actor_id AND ($2::text IS NULL OR $2='contributions') AND a.event IN ('resolved','assessed','reassessed','closed')))
), outcomes AS (
    SELECT 'ticket' AS record_type,t.id,t.title,t.status,NULL::bigint AS project_id,t.id AS row_id,a.actor_id,'resolved' AS action,a.occurred_at
    FROM tickets t CROSS JOIN LATERAL (
        SELECT actor_id,occurred_at FROM ticket_activity WHERE ticket_id=t.id AND kind='resolved' ORDER BY occurred_at DESC,id DESC LIMIT 1
    ) a
    WHERE $1::bigint IS NULL AND ($2::text IS NULL OR $2='accomplishments') AND t.status IN ('resolved','closed')
    UNION ALL
    SELECT CASE WHEN t.parent_id IS NULL THEN 'task' ELSE 'subtask' END,t.id,t.title,t.status,NULL,t.id,t.completed_by,'completed',t.completed_at
    FROM tasks t WHERE $1::bigint IS NULL AND ($2::text IS NULL OR $2='accomplishments') AND t.status='done'
    UNION ALL
    SELECT 'project',p.id,p.title,p.status,p.id,p.id,p.completed_by,'completed',p.completed_at
    FROM projects p WHERE $1::bigint IS NULL AND ($2::text IS NULL OR $2='accomplishments') AND p.status='completed'
    UNION ALL
    SELECT 'milestone',m.id,m.title,m.status,m.project_id,m.id,m.completed_by,'completed',m.completed_at
    FROM project_milestones m WHERE $1::bigint IS NULL AND ($2::text IS NULL OR $2='accomplishments') AND m.status='completed'
), recent_outcomes AS (
    SELECT o.* FROM outcomes o CROSS JOIN bounds b WHERE o.occurred_at BETWEEN b.recent_from AND b.as_of
), service_work AS (
    SELECT bucket.section,c.kind,c.id,c.title,c.reference,c.status,c.priority,r.outstanding,
           CASE WHEN bucket.section='scheduled_changes' THEN (extract(epoch FROM w.planned_start)*1000000)::bigint
                ELSE -(extract(epoch FROM c.updated_at)*1000000)::bigint END AS sort_key
    FROM service_catalog c CROSS JOIN bounds b
    LEFT JOIN changes w ON c.kind='change' AND w.id=c.id
    LEFT JOIN current_change_review r ON c.kind='change' AND r.id=c.id
    CROSS JOIN LATERAL (VALUES
        (CASE WHEN c.kind='problem' AND c.status NOT IN ('resolved','closed','cancelled') THEN 'problems'
              WHEN $1::bigint IS NOT NULL AND c.kind='change' AND c.status IN ('draft','pending_review','planned','in_progress') THEN 'changes' END),
        (CASE WHEN $1::bigint IS NULL AND w.status IN ('planned','in_progress') AND w.planned_end>b.as_of
                   AND w.planned_start<((b.today+7)::timestamp AT TIME ZONE 'Asia/Manila') THEN 'scheduled_changes' END),
        (CASE WHEN r.outstanding IS NOT NULL AND ($1::bigint IS NULL OR NOT ($1=ANY(r.ineligible_reviewers))) THEN 'reviews' END)
    ) bucket(section)
    WHERE $2::text IS NULL AND bucket.section IS NOT NULL AND
        (bucket.section='reviews' OR $1::bigint IS NULL OR EXISTS (SELECT 1 FROM service_assignments a WHERE a.user_id=$1
              AND CASE WHEN c.kind='problem' THEN a.problem_id=c.id ELSE a.change_id=c.id END))
), governance_work AS (
    SELECT c.kind,c.id,c.title,c.reference,c.status,c.priority,
           coalesce(f.deadline,r.deadline) AS deadline,r.review_date
    FROM service_catalog c
    LEFT JOIN findings f ON c.kind='finding' AND f.id=c.id
    LEFT JOIN risks r ON c.kind='risk' AND r.id=c.id
    WHERE c.kind IN ('finding','risk') AND c.status NOT IN ('resolved','closed','cancelled')
      AND ($1::bigint IS NULL OR EXISTS (SELECT 1 FROM service_assignments a
           WHERE a.user_id=$1 AND (CASE WHEN c.kind='finding' THEN a.finding_id ELSE a.risk_id END)=c.id))
), entries AS (
    SELECT bucket.section,w.record_type,w.id,w.title,w.reference,w.status,w.priority,w.deadline,w.blocked,w.overdue,w.project_id,
           CASE WHEN bucket.section IN ('overdue','due_today','upcoming') THEN 0 ELSE w.rank END AS rank,
           w.sort_key,w.id AS row_id,NULL::bigint AS actor_id,NULL::text AS action,NULL::timestamptz AS occurred_at
    FROM work w CROSS JOIN bounds b CROSS JOIN LATERAL (VALUES
        (w.record_type || 's'),
        (CASE WHEN w.blocked THEN 'blocked_' || w.record_type || 's' END),
        (CASE WHEN w.overdue THEN 'overdue'
              WHEN $1::bigint IS NOT NULL AND w.deadline=b.today THEN 'due_today'
              WHEN w.deadline>=b.today AND w.deadline<b.today+7 THEN 'upcoming' END)
    ) bucket(section) JOIN sections s ON s.name=bucket.section
    UNION ALL
    SELECT CASE WHEN $1::bigint IS NULL THEN 'activity' ELSE 'contributions' END,
           a.record_type,a.id,a.title,NULL,a.status,NULL,NULL,false,false,a.project_id,0,
           -(extract(epoch FROM a.occurred_at)*1000000)::bigint,a.row_id,a.actor_id,a.action,a.occurred_at
    FROM actions a
    UNION ALL
    SELECT 'accomplishments',o.record_type,o.id,o.title,NULL,o.status,NULL,NULL,false,false,o.project_id,0,
           -(extract(epoch FROM o.occurred_at)*1000000)::bigint,o.row_id,o.actor_id,o.action,o.occurred_at
    FROM recent_outcomes o
    UNION ALL
    SELECT s.section,s.kind,s.id,s.title,s.reference,s.status,s.priority,NULL,false,false,NULL,0,s.sort_key,s.id,NULL,s.outstanding,NULL
    FROM service_work s
    UNION ALL
    SELECT bucket.section,g.kind,g.id,g.title,g.reference,g.status,g.priority,d.day,false,coalesce(d.day<b.today,false),NULL,0,
           coalesce((d.day-date '2000-01-01')::bigint,9223372036854775807),g.id,NULL,NULL,NULL
    FROM governance_work g CROSS JOIN bounds b
    CROSS JOIN LATERAL (VALUES
        (g.kind || 's'),
        (CASE WHEN g.kind='risk' AND g.priority IN ('high','critical') THEN 'elevated_risks' END),
        (CASE WHEN g.kind='finding' AND g.deadline<b.today THEN 'remediation_overdue' END),
        (CASE WHEN g.review_date<b.today+7 AND ($1::bigint IS NOT NULL OR g.review_date>=b.today) THEN 'risk_reviews' END),
        (CASE WHEN g.deadline<b.today THEN 'overdue'
              WHEN $1::bigint IS NOT NULL AND g.deadline=b.today THEN 'due_today'
              WHEN g.deadline>=b.today AND g.deadline<b.today+7 THEN 'upcoming' END)
    ) bucket(section)
    CROSS JOIN LATERAL (SELECT CASE WHEN bucket.section='risk_reviews' THEN g.review_date ELSE g.deadline END AS day) d
    JOIN sections s ON s.name=bucket.section
    UNION ALL
    SELECT bucket.section,'maintenance_task',t.id,t.title,s.reference,t.status,t.priority,t.deadline,false,
           bucket.section='maintenance_overdue',NULL,0,(t.deadline-date '2000-01-01')::bigint,
           t.id,CASE WHEN t.status='done' THEN t.completed_by END,NULL,t.completed_at
    FROM maintenance_occurrences o JOIN tasks t ON t.id=o.task_id
    JOIN maintenance_schedule_display s ON s.id=o.schedule_id CROSS JOIN bounds b
    CROSS JOIN LATERAL (SELECT CASE
        WHEN t.status='done' AND t.completed_at BETWEEN b.recent_from AND b.as_of THEN 'maintenance_completed'
        WHEN t.status IN ('open','in_progress','on_hold') AND t.deadline<b.today THEN 'maintenance_overdue'
        WHEN t.status IN ('open','in_progress','on_hold') AND t.deadline BETWEEN b.today AND b.today+6 THEN 'maintenance_upcoming'
        END AS section) bucket
    JOIN sections sec ON sec.name=bucket.section
    WHERE $1::bigint IS NULL OR EXISTS (SELECT 1 FROM task_assignments a WHERE a.task_id=t.id AND a.user_id=$1)
    UNION ALL
    SELECT 'maintenance_upcoming','maintenance_schedule',s.id,s.title,s.reference,'planned',NULL,f.scheduled_date,false,false,NULL,0,
           (f.scheduled_date-date '2000-01-01')::bigint,s.id,NULL,NULL,NULL
    FROM sections sec CROSS JOIN bounds b
    CROSS JOIN LATERAL maintenance_future(b.today,b.today+7) f JOIN maintenance_schedule_display s ON s.id=f.schedule_id
    WHERE sec.name='maintenance_upcoming' AND ($1::bigint IS NULL OR $1=ANY(s.assignee_ids))
), totals AS (
    SELECT section,count(*) AS total FROM entries GROUP BY section
), ranked AS (
    SELECT e.*,row_number() OVER (PARTITION BY section ORDER BY
        CASE WHEN e.section='tickets' THEN e.rank ELSE 0 END,e.sort_key,e.rank,e.record_type COLLATE "C",e.row_id) AS position
    FROM entries e WHERE $3::bigint IS NULL OR (e.sort_key,e.record_type COLLATE "C",e.row_id)>($3::bigint,$4::text,$5::bigint)
), pages AS (
    SELECT r.section,jsonb_agg(jsonb_build_object(
        'key',r.record_type || ':' || r.row_id ||
            CASE WHEN r.record_type='maintenance_schedule' THEN ':'||r.deadline ELSE '' END,
        'record_type',r.record_type,'id',r.id,'title',r.title,'reference',r.reference,
        'status',r.status,'priority',r.priority,'deadline',r.deadline,'blocked',r.blocked,'overdue',r.overdue,
        'project_id',r.project_id,'project_title',p.title,'actor',u.username,'action',r.action,'occurred_at',r.occurred_at,
        'sort_key',r.sort_key,'row_id',r.row_id,'progress',progress.data,'scheduled_at',w.planned_start
    ) ORDER BY r.position) AS items
    FROM ranked r LEFT JOIN projects p ON p.id=r.project_id AND r.record_type='milestone'
    LEFT JOIN auth_users u ON u.id=r.actor_id
    LEFT JOIN changes w ON r.record_type='change' AND w.id=r.id
    LEFT JOIN LATERAL (
        SELECT jsonb_build_object('done',p.done_tasks,'eligible',p.eligible_tasks) AS data
        FROM project_display p WHERE r.section='projects' AND p.id=r.id AND r.position<=$6::bigint
    ) progress ON true
    WHERE r.position<=$6::bigint GROUP BY r.section
)
SELECT jsonb_build_object(
    'today',b.today,'as_of',b.as_of,'time_zone','Asia/Manila',
    'ticket_status',coalesce((SELECT jsonb_object_agg(status,n) FROM (SELECT status,count(*) n FROM tickets_in_scope GROUP BY status) t),'{}'),
    'ticket_priority',coalesce((SELECT jsonb_object_agg(priority,n) FROM (SELECT priority,count(*) n FROM tickets_in_scope GROUP BY priority) t),'{}'),
    'accomplishments_by_type',coalesce((SELECT jsonb_object_agg(record_type,n) FROM (SELECT record_type,count(*) n FROM recent_outcomes GROUP BY record_type) o),'{}'),
    'sections',(SELECT jsonb_object_agg(s.name,jsonb_build_object('total',coalesce(t.total,0),'items',coalesce(p.items,'[]'),'next_cursor',NULL))
                FROM sections s LEFT JOIN totals t ON t.section=s.name LEFT JOIN pages p ON p.section=s.name)
)::text FROM bounds b
