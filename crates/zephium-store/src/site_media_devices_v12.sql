-- Fork (T-787): the camera and microphone a person chose for a site.
-- Application-wide, in the fork database, keyed by profile and the site's
-- canonical origin. A device is kept by the label the page lists it under,
-- which names the same device on every site; NULL is the automatic choice,
-- and a row with neither device is not kept.
CREATE TABLE site_media_devices (
    profile_id TEXT NOT NULL CHECK (length(CAST(profile_id AS BLOB)) BETWEEN 1 AND 64),
    origin TEXT NOT NULL CHECK (
        length(CAST(origin AS BLOB)) BETWEEN 1 AND 512 AND instr(CAST(origin AS BLOB), X'00') = 0
    ),
    camera TEXT CHECK (
        camera IS NULL OR (
            length(CAST(camera AS BLOB)) BETWEEN 1 AND 512 AND instr(CAST(camera AS BLOB), X'00') = 0
        )
    ),
    microphone TEXT CHECK (
        microphone IS NULL OR (
            length(CAST(microphone AS BLOB)) BETWEEN 1 AND 512
            AND instr(CAST(microphone AS BLOB), X'00') = 0
        )
    ),
    CHECK (camera IS NOT NULL OR microphone IS NOT NULL),
    PRIMARY KEY (profile_id, origin)
) STRICT, WITHOUT ROWID;
