WITH input AS (
    SELECT $1::text AS report, $2::text AS period, $6::bigint AS person, $7::text AS module,
           $8::text AS status_filter, $9::text AS priority_filter, $10::text AS category_filter,
           $11::text AS assignment, $12::bigint AS assignee, $13::text AS detail,
           statement_timestamp() AS as_of, (statement_timestamp() AT TIME ZONE 'Asia/Manila')::date AS today,
           coalesce($3::text::date,(statement_timestamp() AT TIME ZONE 'Asia/Manila')::date) AS anchor
), starts AS (
    SELECT *, CASE period
        WHEN 'custom' THEN $4::text::date WHEN 'daily' THEN anchor
        ELSE date_trunc(CASE period WHEN 'weekly' THEN 'week' WHEN 'monthly' THEN 'month'
             WHEN 'quarterly' THEN 'quarter' WHEN 'annual' THEN 'year' END, anchor::timestamp)::date END AS first_day FROM input
), range AS (
    SELECT *, CASE period WHEN 'custom' THEN $5::text::date+1 WHEN 'daily' THEN first_day+1
        WHEN 'weekly' THEN first_day+7 WHEN 'monthly' THEN (first_day+interval '1 month')::date
        WHEN 'quarterly' THEN (first_day+interval '3 months')::date
        WHEN 'annual' THEN (first_day+interval '1 year')::date END AS end_day FROM starts
), bounds AS (
    SELECT *, (first_day::timestamp AT TIME ZONE 'Asia/Manila') AS from_ts, (end_day::timestamp AT TIME ZONE 'Asia/Manila') AS to_ts,
        end_day-first_day BETWEEN 1 AND 366 AS valid,
        CASE WHEN end_day-first_day<=31 THEN 'day' WHEN end_day-first_day<=93 THEN 'week' ELSE 'month' END AS grain
    FROM range
), catalog(kind, id, title, status, priority, category, created_at, deadline, review_day, project_id, parent_id, schedule_id, scheduled_day, blocked, assigned, completed_at, completed_by, implementation_start) AS (
    SELECT 'ticket'::text,
           r.id,
           r.title,
           r.status,
           'p'||r.priority,
           r.category,
           r.created_at,
           NULL::date,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM ticket_assignments a WHERE a.ticket_id=r.id ORDER BY a.user_id),
           NULL::timestamptz,
           NULL::bigint,
           NULL::timestamptz
    FROM tickets r
    UNION ALL
    SELECT 'problem'::text,
           r.id,
           r.title,
           r.status,
           r.priority,
           NULL::text,
           r.created_at,
           NULL::date,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM service_assignments a WHERE a.problem_id=r.id ORDER BY a.user_id),
           NULL::timestamptz,
           NULL::bigint,
           NULL::timestamptz
    FROM problems r
    UNION ALL
    SELECT 'change'::text,
           r.id,
           r.title,
           r.status,
           r.risk,
           r.change_type,
           r.created_at,
           (r.planned_end AT TIME ZONE 'Asia/Manila')::date,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM service_assignments a WHERE a.change_id=r.id ORDER BY a.user_id),
           CASE WHEN r.status='completed' THEN r.actual_end END,
           NULL::bigint,
           r.actual_start
    FROM changes r
    UNION ALL
    SELECT 'finding'::text,
           r.id,
           r.title,
           r.status,
           r.severity,
           r.category,
           r.created_at,
           r.deadline,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM service_assignments a WHERE a.finding_id=r.id ORDER BY a.user_id),
           NULL::timestamptz,
           NULL::bigint,
           NULL::timestamptz
    FROM findings r
    UNION ALL
    SELECT 'risk'::text,
           r.id,
           r.title,
           r.status,
           coalesce(r.residual_class,r.initial_class),
           r.strategy,
           r.created_at,
           r.deadline,
           r.review_date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM service_assignments a WHERE a.risk_id=r.id ORDER BY a.user_id),
           NULL::timestamptz,
           NULL::bigint,
           NULL::timestamptz
    FROM risks r
    UNION ALL
    SELECT CASE WHEN o.task_id IS NOT NULL THEN 'maintenance' WHEN r.parent_id IS NULL THEN 'task' ELSE 'subtask' END,
           r.id,
           r.title,
           CASE WHEN o.task_id IS NOT NULL AND r.status='cancelled' THEN 'skipped' ELSE r.status END,
           r.priority,
           o.category,
           r.created_at,
           r.deadline,
           NULL::date,
           coalesce(r.project_id,p.project_id),
           r.parent_id,
           o.schedule_id,
           o.original_date,
           state.blocked,
           ARRAY(SELECT a.user_id FROM task_assignments a WHERE a.task_id=r.id ORDER BY a.user_id),
           r.completed_at,
           r.completed_by,
           NULL::timestamptz
    FROM tasks r LEFT JOIN maintenance_occurrences o ON o.task_id=r.id
    JOIN task_relationship_state state ON state.id=r.id
    LEFT JOIN tasks p ON p.id=r.parent_id
    UNION ALL
    SELECT 'project'::text,
           r.id,
           r.title,
           r.status,
           r.priority,
           NULL::text,
           r.created_at,
           r.deadline,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM project_assignments a WHERE a.project_id=r.id ORDER BY a.user_id),
           r.completed_at,
           r.completed_by,
           NULL::timestamptz
    FROM projects r
    UNION ALL
    SELECT 'milestone'::text,
           r.id,
           r.title,
           r.status,
           NULL::text,
           NULL::text,
           r.created_at,
           r.deadline,
           NULL::date,
           r.project_id,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY(SELECT a.user_id FROM project_assignments a WHERE a.project_id=r.project_id ORDER BY a.user_id),
           r.completed_at,
           r.completed_by,
           NULL::timestamptz
    FROM project_milestones r
    UNION ALL
    SELECT 'knowledge'::text,
           a.id,
           r.title,
           r.status,
           NULL::text,
           r.category,
           a.created_at,
           NULL::date,
           NULL::date,
           NULL::bigint,
           NULL::bigint,
           NULL::bigint,
           NULL::date,
           false,
           ARRAY[]::bigint[],
           NULL::timestamptz,
           NULL::bigint,
           NULL::timestamptz
    FROM knowledge_articles a JOIN knowledge_revisions r ON r.article_id=a.id AND r.version=a.version
), scope AS MATERIALIZED (
    SELECT c.*, CASE WHEN c.kind IN ('task','subtask') THEN 'tasks' WHEN c.kind IN ('project','milestone') THEN 'projects'
                WHEN c.kind IN ('knowledge','maintenance') THEN c.kind ELSE c.kind||'s' END AS module,
        c.status IN ('resolved','closed','completed','done') AS complete,
        c.kind<>'knowledge' AND c.status NOT IN ('resolved','closed','completed','done','cancelled','failed','rolled_back','skipped') AS active,
        CASE c.kind WHEN 'ticket' THEN 'IT-' WHEN 'problem' THEN 'PRB-' WHEN 'change' THEN 'CHG-'
          WHEN 'finding' THEN 'FND-' WHEN 'risk' THEN 'RSK-' WHEN 'project' THEN 'PRJ-' WHEN 'knowledge' THEN 'KB-'
          WHEN 'maintenance' THEN 'PM-' WHEN 'milestone' THEN 'MS-' ELSE 'TSK-' END
          ||lpad(coalesce(c.schedule_id,c.id)::text,greatest(6,length(coalesce(c.schedule_id,c.id)::text)),'0') AS reference
    FROM catalog c CROSS JOIN bounds b
    WHERE b.valid AND (b.module IS NULL OR b.module=CASE WHEN c.kind IN ('task','subtask') THEN 'tasks'
           WHEN c.kind IN ('project','milestone') THEN 'projects' WHEN c.kind IN ('knowledge','maintenance') THEN c.kind ELSE c.kind||'s' END)
      AND CASE b.report
          WHEN 'service' THEN c.kind IN ('ticket','problem','change')
          WHEN 'work' THEN c.kind IN ('task','subtask','project','milestone')
          WHEN 'governance' THEN c.kind IN ('finding','risk')
          WHEN 'maintenance' THEN c.kind='maintenance'
          WHEN 'workload' THEN c.kind<>'knowledge' ELSE true END
      AND (b.status_filter IS NULL OR b.status_filter=c.status)
      AND (b.priority_filter IS NULL OR b.priority_filter=c.priority)
      AND (b.category_filter IS NULL OR lower(b.category_filter)=lower(c.category))
      AND (b.assignee IS NULL OR b.assignee=ANY(c.assigned))
      AND CASE b.assignment WHEN 'assigned' THEN cardinality(c.assigned)>0 WHEN 'unassigned' THEN cardinality(c.assigned)=0
           WHEN 'joint' THEN cardinality(c.assigned)>1 ELSE true END
), raw_events(kind,record_id,event_id,actor_id,action,at) AS (
    SELECT 'ticket',a.ticket_id,a.id,a.actor_id,CASE WHEN a.kind='updated' THEN 'reopened' ELSE a.kind END,a.occurred_at
    FROM bounds b JOIN ticket_activity a ON a.occurred_at>=b.from_ts AND a.occurred_at<b.to_ts
    WHERE b.valid AND a.kind IN ('resolved','work_update','updated')
      AND (a.kind IN ('resolved','work_update') OR (a.kind='updated' AND a.snapshot->>'status'='reopened'
      AND (SELECT p.snapshot->>'status' FROM ticket_activity p WHERE p.ticket_id=a.ticket_id AND p.id<a.id AND p.snapshot IS NOT NULL ORDER BY p.id DESC LIMIT 1)
          IS DISTINCT FROM 'reopened'))
    UNION ALL
    SELECT 'task',a.task_id,a.id,a.actor_id,a.event,a.occurred_at FROM bounds b
    JOIN task_activity a ON a.occurred_at>=b.from_ts AND a.occurred_at<b.to_ts
    WHERE b.valid AND a.event IN ('completed','reopened')
    UNION ALL
    SELECT CASE WHEN a.milestone_id IS NULL THEN 'project' ELSE 'milestone' END,coalesce(a.milestone_id,a.project_id),a.id,a.actor_id,a.event,a.occurred_at
    FROM bounds b JOIN project_activity a ON a.occurred_at>=b.from_ts AND a.occurred_at<b.to_ts
    WHERE b.valid AND a.event IN ('completed','reopened')
    UNION ALL
    SELECT CASE WHEN a.problem_id IS NOT NULL THEN 'problem' WHEN a.change_id IS NOT NULL THEN 'change'
           WHEN a.finding_id IS NOT NULL THEN 'finding' ELSE 'risk' END,
           coalesce(a.problem_id,a.change_id,a.finding_id,a.risk_id),a.id,a.actor_id,
           CASE WHEN a.change_id IS NOT NULL AND a.event='in_progress' THEN 'implementation_started' ELSE a.event END,a.occurred_at
    FROM bounds b JOIN service_activity a ON a.occurred_at>=b.from_ts AND a.occurred_at<b.to_ts
    WHERE b.valid AND a.event IN ('resolved','reopened','completed','assessed','reassessed','treatment_in_progress','monitoring','reviewed','in_progress','closed')
      AND (a.event IN ('resolved','reopened','completed','assessed','reassessed','treatment_in_progress','monitoring','reviewed')
           OR (a.change_id IS NOT NULL AND a.event='in_progress' AND a.details#>>'{transition,implementation_actor}'='true')
           OR (a.risk_id IS NOT NULL AND a.event='closed'))
    UNION ALL
    SELECT 'maintenance',a.task_id,a.id,a.actor_id,a.event,a.occurred_at FROM bounds b
    JOIN maintenance_activity a ON a.occurred_at>=b.from_ts AND a.occurred_at<b.to_ts
    WHERE b.valid AND a.task_id IS NOT NULL AND a.event IN ('completed','reopened','skipped')
    UNION ALL
    SELECT 'knowledge',r.article_id,r.version,r.editor_id,'knowledge_revision',r.updated_at FROM bounds b
    JOIN knowledge_revisions r ON r.updated_at>=b.from_ts AND r.updated_at<b.to_ts
    WHERE b.valid AND r.status='published'
       AND NOT EXISTS (SELECT FROM knowledge_revisions prior WHERE prior.article_id=r.article_id AND prior.version=r.version-1
             AND prior.status='published' AND (prior.title,prior.summary,prior.article_type,prior.category,prior.tags,prior.content,prior.references_url)
               IS NOT DISTINCT FROM (r.title,r.summary,r.article_type,r.category,r.tags,r.content,r.references_url))
), latest_evidence AS (
    SELECT s.kind,s.id,e.actor_id,e.at
    FROM scope s CROSS JOIN bounds b
    LEFT JOIN LATERAL (
      SELECT actor_id,at FROM (
        SELECT a.actor_id,a.occurred_at AS at,a.id FROM ticket_activity a WHERE s.kind='ticket' AND a.ticket_id=s.id AND a.kind='resolved'
        UNION ALL SELECT a.actor_id,a.occurred_at,a.id FROM service_activity a WHERE
            ((s.kind='problem' AND a.problem_id=s.id) OR (s.kind='finding' AND a.finding_id=s.id)) AND a.event='resolved'
        UNION ALL SELECT a.actor_id,a.occurred_at,a.id FROM service_activity a WHERE s.kind='change' AND a.change_id=s.id AND a.event='completed'
        UNION ALL SELECT a.actor_id,a.occurred_at,a.id FROM service_activity a WHERE s.kind='risk' AND a.risk_id=s.id AND a.event='closed'
      ) events WHERE at<=b.as_of ORDER BY at DESC,id DESC LIMIT 1
    ) e ON true WHERE s.complete
), history AS MATERIALIZED (
    SELECT s.kind,s.id,e.event_id,e.actor_id,e.action,e.at,
           e.action IN ('resolved','completed') OR (s.kind='risk' AND e.action='closed') AS completion
    FROM raw_events e JOIN scope s ON s.id=e.record_id AND (s.kind=e.kind OR (e.kind='task' AND s.kind='subtask'))
    CROSS JOIN bounds b
    WHERE e.at<=b.as_of AND (b.person IS NULL OR e.actor_id=b.person)
    UNION ALL
    SELECT s.kind,s.id,0,s.completed_by,'completed',s.completed_at,true FROM scope s CROSS JOIN bounds b
    WHERE s.complete AND s.completed_at>=b.from_ts AND s.completed_at<b.to_ts AND s.completed_at<=b.as_of
      AND (b.person IS NULL OR b.person=s.completed_by)
      AND NOT EXISTS (SELECT FROM raw_events e WHERE e.record_id=s.id AND e.action='completed'
              AND e.at>=s.completed_at AND e.at<=b.as_of AND (e.kind=s.kind OR (e.kind='task' AND s.kind='subtask')))
      AND NOT (s.kind='change' AND EXISTS (SELECT FROM latest_evidence e WHERE e.kind=s.kind AND e.id=s.id AND e.at IS NOT NULL))
), unique_outcomes AS (
    SELECT DISTINCT ON (h.kind,h.id) h.kind,h.id,h.at,
        CASE WHEN s.kind IN ('ticket','problem') AND h.at>=s.created_at THEN extract(epoch FROM h.at-s.created_at)
             WHEN s.kind='change' AND h.at>=s.implementation_start THEN extract(epoch FROM h.at-s.implementation_start) END AS duration
    FROM history h JOIN scope s USING(kind,id)
    WHERE h.completion AND s.status NOT IN ('cancelled','skipped')
    ORDER BY h.kind,h.id,h.at DESC,h.event_id DESC
), current_scope AS MATERIALIZED (
    SELECT s.*, s.active AND s.deadline<b.today AS overdue,
           s.active AND s.deadline BETWEEN b.today AND b.today+6 AS upcoming,
           s.active AND s.review_day<b.today AS review_overdue,
           s.active AND s.review_day BETWEEN b.today AND b.today+6 AS review_upcoming
    FROM scope s CROSS JOIN bounds b WHERE b.person IS NULL OR b.person=ANY(s.assigned)
), future AS (
    SELECT w.horizon,f.schedule_id,f.scheduled_date,s.title,s.reference,s.category,s.assignee_ids,t.priority
    FROM bounds b CROSS JOIN LATERAL (
        SELECT 'current' AS horizon,b.today AS start_day,b.today+7 AS stop_day
        UNION ALL
        SELECT 'period',d::date,least(d::date+42,b.end_day)
        FROM generate_series(greatest(b.first_day,b.today)::timestamp,
            CASE WHEN b.valid THEN (b.end_day-1)::timestamp END,interval '42 days') d
    ) w
    CROSS JOIN LATERAL maintenance_future(w.start_day,w.stop_day) f
    JOIN maintenance_schedule_display s ON s.id=f.schedule_id
    JOIN maintenance_templates t ON t.id=s.template_id
    WHERE b.valid AND b.report IN ('department','maintenance','workload','trends')
       AND (b.module IS NULL OR b.module='maintenance') AND (b.status_filter IS NULL OR b.status_filter='planned')
       AND (b.priority_filter IS NULL OR b.priority_filter=t.priority)
       AND (b.category_filter IS NULL OR lower(b.category_filter)=lower(s.category))
       AND (b.person IS NULL OR b.person=ANY(s.assignee_ids)) AND (b.assignee IS NULL OR b.assignee=ANY(s.assignee_ids))
       AND CASE b.assignment WHEN 'assigned' THEN cardinality(s.assignee_ids)>0 WHEN 'unassigned' THEN cardinality(s.assignee_ids)=0
             WHEN 'joint' THEN cardinality(s.assignee_ids)>1 ELSE true END
), stats AS (
    SELECT kind,count(*) FILTER(WHERE active) AS active,count(*) FILTER(WHERE overdue) AS overdue,
       count(*) FILTER(WHERE upcoming) AS upcoming,count(*) FILTER(WHERE active AND blocked) AS blocked,
       count(*) FILTER(WHERE active AND cardinality(assigned)=0) AS unassigned,
       count(*) FILTER(WHERE active AND cardinality(assigned)>0) AS assigned,
       count(*) FILTER(WHERE active AND cardinality(assigned)>1) AS joint,
       count(*) FILTER(WHERE complete) AS completed,
       count(*) FILTER(WHERE complete AND completed_by IS NULL AND NOT EXISTS
          (SELECT FROM latest_evidence e WHERE e.kind=c.kind AND e.id=c.id AND e.actor_id IS NOT NULL)) AS missing_actor,
       count(*) FILTER(WHERE active AND priority IN ('high','critical') AND kind='risk') AS elevated_risk,
       count(*) FILTER(WHERE review_upcoming) AS review_upcoming,count(*) FILTER(WHERE review_overdue) AS review_overdue
    FROM current_scope c GROUP BY kind
), maintenance_stats AS (
    SELECT count(*) AS scheduled,count(*) FILTER(WHERE status='skipped') AS skipped,
        count(*) FILTER(WHERE deadline<=b.today AND status<>'skipped') AS eligible,
        count(*) FILTER(WHERE deadline<=b.today AND status='done') AS completed_eligible
    FROM current_scope c CROSS JOIN bounds b
    WHERE c.kind='maintenance' AND c.scheduled_day>=b.first_day AND c.scheduled_day<b.end_day
), detail_rows(kind,id,reference,title,module,status,priority,category,deadline,review_day,project_id,parent_id,schedule_id,scheduled_day,blocked,overdue,actor_id,action,at,row_id,source) AS (
    SELECT s.kind,s.id,s.reference,s.title,s.module,s.status,s.priority,s.category,s.deadline,s.review_day,s.project_id,s.parent_id,s.schedule_id,s.scheduled_day,
        false,false,h.actor_id,h.action,h.at,h.event_id,'history'::text
    FROM history h JOIN scope s USING(kind,id) CROSS JOIN bounds b WHERE b.detail='history'
    UNION ALL
    SELECT c.kind,c.id,c.reference,c.title,c.module,c.status,c.priority,c.category,c.deadline,c.review_day,c.project_id,c.parent_id,c.schedule_id,c.scheduled_day,
        c.blocked,coalesce(c.overdue,false),CASE WHEN c.complete THEN coalesce(c.completed_by,e.actor_id) END,
        NULL,CASE WHEN c.complete THEN coalesce(c.completed_at,e.at) END,0,'current'
    FROM current_scope c CROSS JOIN bounds b LEFT JOIN latest_evidence e USING(kind,id)
    WHERE b.detail='current'
    UNION ALL
    SELECT 'maintenance_schedule',f.schedule_id,f.reference,f.title,'maintenance','planned',f.priority,f.category,f.scheduled_date,NULL,NULL,NULL,f.schedule_id,
        f.scheduled_date,false,false,NULL,NULL,NULL,0,'forecast'
    FROM future f CROSS JOIN bounds b WHERE b.detail='current' AND f.horizon='current'
), ordered AS MATERIALIZED (
    SELECT d.*,row_number() OVER report_order AS position
    FROM detail_rows d
    WINDOW report_order AS (ORDER BY at DESC NULLS LAST, deadline NULLS LAST, kind,id,scheduled_day NULLS LAST,row_id DESC)
    ORDER BY at DESC NULLS LAST, deadline NULLS LAST, kind,id,scheduled_day NULLS LAST,row_id DESC
    LIMIT $15::bigint OFFSET $14::bigint
), page AS (
    SELECT d.*,u.username AS actor,coalesce(related.links,'[]'::jsonb) AS links,
           to_char(d.at AT TIME ZONE 'Asia/Manila','YYYY-MM-DD HH24:MI:SS') AS at_manila
    FROM ordered d LEFT JOIN auth_users u ON u.id=d.actor_id
    LEFT JOIN LATERAL (
        SELECT jsonb_agg(x ORDER BY x.kind,x.id) AS links FROM (
          SELECT DISTINCT v.kind,v.id FROM (
            SELECT link.kind,link.id FROM service_links l
            CROSS JOIN LATERAL (VALUES ('ticket',l.ticket_id),('task',l.task_id),('project',l.project_id),('problem',l.problem_id),
                 ('change',l.change_id),('finding',l.finding_id),('risk',l.risk_id)) link(kind,id)
            WHERE (d.kind='ticket' AND l.ticket_id=d.id)
               OR (d.kind IN ('task','subtask','maintenance') AND l.task_id=d.id)
               OR (d.kind='project' AND l.project_id=d.id)
               OR (d.kind='problem' AND l.problem_id=d.id)
               OR (d.kind='change' AND l.change_id=d.id)
               OR (d.kind='finding' AND l.finding_id=d.id)
               OR (d.kind='risk' AND l.risk_id=d.id)
            UNION ALL
            SELECT link.kind,link.id FROM maintenance_links m
            CROSS JOIN LATERAL (VALUES ('finding',m.finding_id),('risk',m.risk_id),('project',m.project_id),('change',m.change_id)) link(kind,id)
            WHERE d.schedule_id=m.schedule_id
            UNION ALL
            SELECT k.kind,k.record_id FROM knowledge_link_display k WHERE d.kind='knowledge' AND k.article_id=d.id
          ) v WHERE v.id IS NOT NULL AND (v.kind,v.id)<>(CASE WHEN d.kind IN ('subtask','maintenance') THEN 'task' ELSE d.kind END,d.id)
          ORDER BY v.kind,v.id LIMIT 8
        ) x
    ) related ON true
), trend AS (
    SELECT date_trunc(b.grain,(o.at AT TIME ZONE 'Asia/Manila'))::date AS bucket,count(*) AS outcomes
    FROM unique_outcomes o CROSS JOIN bounds b GROUP BY bucket
), trend_activity AS (
    SELECT date_trunc(b.grain,(h.at AT TIME ZONE 'Asia/Manila'))::date AS bucket,count(*) AS events
    FROM history h CROSS JOIN bounds b GROUP BY bucket
), trend_buckets AS (
    SELECT d::date AS bucket
    FROM bounds b CROSS JOIN LATERAL generate_series(
       date_trunc(b.grain,b.first_day::timestamp),
       CASE WHEN b.valid THEN (b.end_day-1)::timestamp END,
       CASE b.grain WHEN 'day' THEN interval '1 day' WHEN 'week' THEN interval '1 week' ELSE interval '1 month' END
    ) d
)
SELECT CASE WHEN NOT b.valid THEN jsonb_build_object('error','Select an inclusive date range of at most 366 days.')
       WHEN b.person IS NOT NULL AND person.username IS NULL THEN jsonb_build_object('error','Choose an existing staff member.')
       WHEN b.assignee IS NOT NULL AND assignee.username IS NULL THEN jsonb_build_object('error','Choose an existing assignee.')
       ELSE jsonb_build_object(
    'as_of',b.as_of,'generated_manila',to_char(b.as_of AT TIME ZONE 'Asia/Manila','YYYY-MM-DD HH24:MI:SS'),
    'today',b.today,'from',b.first_day,'to',b.end_day-1,'period',b.period,'time_zone','Asia/Manila','grain',b.grain,'person',person.username,'assignee',assignee.username,
    'history_totals',coalesce((SELECT jsonb_object_agg(kind,n) FROM (SELECT kind,count(*) n FROM unique_outcomes GROUP BY kind) t),'{}'),
    'activity_totals',coalesce((SELECT jsonb_object_agg(action,n) FROM (SELECT action,count(*) n FROM history GROUP BY action) t),'{}'),
    'knowledge_articles',(SELECT count(DISTINCT id) FROM history WHERE kind='knowledge'),
    'contributed_records',(SELECT count(*) FROM (SELECT DISTINCT kind,id FROM history WHERE action NOT IN ('reopened','skipped')) x),
    'durations',coalesce((SELECT jsonb_agg(t ORDER BY kind) FROM
        (SELECT kind,count(duration) AS samples,round(avg(duration)::numeric / 3600,2) AS average_hours
         FROM unique_outcomes WHERE duration IS NOT NULL GROUP BY kind) t),'[]'),
    'current',coalesce((SELECT jsonb_agg(s ORDER BY kind) FROM stats s),'[]'),
    'maintenance',(SELECT to_jsonb(m) FROM maintenance_stats m) || (SELECT jsonb_build_object(
       'forecast',count(*) FILTER(WHERE horizon='current'),'period_forecast',count(*) FILTER(WHERE horizon='period')) FROM future),
    'status_distribution',coalesce((SELECT jsonb_agg(d ORDER BY kind,value) FROM
        (SELECT kind,status AS value,count(*) AS total FROM current_scope GROUP BY kind,status) d),'[]'),
    'priority_distribution',coalesce((SELECT jsonb_agg(d ORDER BY kind,value) FROM
        (SELECT kind,priority AS value,count(*) AS total FROM current_scope WHERE priority IS NOT NULL GROUP BY kind,priority) d),'[]'),
    'trend',coalesce((SELECT jsonb_agg(jsonb_build_object('date',d.bucket,'outcomes',coalesce(t.outcomes,0),'events',coalesce(a.events,0))
                     ORDER BY d.bucket) FROM trend_buckets d LEFT JOIN trend t USING(bucket) LEFT JOIN trend_activity a USING(bucket)),'[]'),
    'total',(SELECT count(*) FROM detail_rows),'items',coalesce((SELECT jsonb_agg(to_jsonb(p)-'position'-'row_id'-'actor_id' ORDER BY position) FROM page p),'[]')
    ) END
FROM bounds b LEFT JOIN auth_users person ON person.id=b.person LEFT JOIN auth_users assignee ON assignee.id=b.assignee
