-- Keeps one row per look of a game: the newest, that is the highest season,
-- then the highest hash. Rows without a look key (a catalog from before the
-- keys) stand alone.
--
-- A predicate on `items` for the WHERE clause of a query on it.
-- Parameters: none.
(
    items.look_key = ''
    OR NOT EXISTS (
        SELECT 1
        FROM items AS newer
        WHERE newer.look_key = items.look_key
          AND newer.game = items.game
          AND (
              COALESCE(newer.season, 0) > COALESCE(items.season, 0)
              OR (
                  COALESCE(newer.season, 0) = COALESCE(items.season, 0)
                  AND newer.hash > items.hash
              )
          )
    )
)
