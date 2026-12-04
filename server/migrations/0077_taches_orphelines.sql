-- #717 : tâches restées « En cours » alors que plus personne ne les tient (agent arrêté, tâche rendue par un humain) :
-- elles repassent « À faire », avec un événement. Seulement celles qu'un agent a prises ou qu'un humain a rendues :
-- une tâche passée « En cours » à la main sans personne ne bouge pas.
INSERT INTO task_events (task_id, user_id, what, via)
SELECT t.id, NULL, 'En cours → À faire : plus personne dessus (rattrapage)', 'Automatique'
FROM tasks t
WHERE t.status = 'doing' AND t.assignee_id IS NULL
  AND NOT EXISTS (SELECT 1 FROM api_tokens a WHERE a.task_id = t.id)
  AND EXISTS (SELECT 1 FROM task_events e WHERE e.task_id = t.id
              AND (e.what LIKE 'Prise (agent%' OR e.what LIKE '% a rendu #%' OR e.what LIKE '% a retiré #%'));

UPDATE tasks SET status = 'todo'
WHERE id IN (SELECT task_id FROM task_events WHERE what = 'En cours → À faire : plus personne dessus (rattrapage)')
  AND status = 'doing';
