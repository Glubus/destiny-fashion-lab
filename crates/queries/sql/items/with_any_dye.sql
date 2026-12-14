-- Keeps the items that have a dye among a list: one of the keys of their
-- `dye_slots` (dye investment hash → channel) is in the list.
--
-- A predicate on `items` for the WHERE clause of a query on it.
-- Parameters:
--   1. a JSON array of the investment hashes (numbers).
EXISTS (
    SELECT 1
    FROM json_each(items.dye_slots) AS dye
    WHERE CAST(dye.key AS INTEGER) IN (SELECT value FROM json_each(?))
)
