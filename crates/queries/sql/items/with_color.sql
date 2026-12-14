-- Keeps the items that are in a color family: it is among the names of their
-- `colors` (a JSON array).
--
-- A predicate on `items` for the WHERE clause of a query on it.
-- Parameters:
--   1. the family name.
EXISTS (
    SELECT 1
    FROM json_each(items.colors) AS family
    WHERE family.value = ?
)
