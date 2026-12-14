-- The 3D assets of the Bungie gear asset database (the downloaded manifest
-- `SQLite` file, not this application's database). `id` is an item hash
-- stored as a signed 32-bit integer.
--
-- Parameters: none.
SELECT
    id,
    json
FROM DestinyGearAssetsDefinition
