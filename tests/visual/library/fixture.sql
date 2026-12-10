-- The one data fixture for the Library and Action panel screenshots (item 183).
-- Applied to a freshly created client database (Schema.sql already run) by
-- both the C++ harness and the Rust renderer. Device addresses point at
-- nothing, so no server answers and the lists are exactly these rows.
DELETE FROM Device;
INSERT INTO Device (Id, Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath)
VALUES (1, 'Studio', '127.0.0.2', 1, '', '', '', '', 'No', 0, '', 0, 0, '', '', ''),
       (2, 'Backup', '127.0.0.3', 1, '', '', '', '', 'No', 0, '', 0, 0, '', '', ''),
       (3, 'Mirror', '127.0.0.4', 1, '', '', '', '', 'Yes', 0, '', 0, 0, '', '', '');

-- Type ids from Schema.sql: 1 AUDIO, 2 DATA, 3 MOVIE, 4 STILL, 5 TEMPLATE.
DELETE FROM Library;
INSERT INTO Library (Name, DeviceId, TypeId, ThumbnailId, Timecode, Size, Timestamp) VALUES
 ('JINGLES/OPENER', 1, 1, 0, '00:00:05:00', 80000, '20251001120000'),
 ('JINGLES/STING_02', 1, 1, 0, '00:00:02:12', 40000, '20251002120000'),
 ('MUSIC/BED_LOOP', 2, 1, 0, '00:03:10:00', 4800000, '20251003120000'),
 ('LOGO', 1, 4, 0, '', 20000, '20251001120000'),
 ('LOGOS/CLIENT_LOGO_WITH_A_VERY_LONG_NAME_THAT_DOES_NOT_FIT', 1, 4, 0, '', 30000, '20251001120000'),
 ('STILLS/CAFÉ_ÜBER_ÆØÅ', 2, 4, 0, '', 25000, '20251004120000'),
 ('TESTCARD', 2, 4, 0, '', 15000, '20251005120000'),
 ('AMB', 1, 3, 0, '00:00:10:00', 6445960, '20251001120000'),
 ('CG1080i50', 1, 3, 0, '00:00:06:00', 6159792, '20251001120000'),
 ('CLIPS/CLIP_001', 1, 3, 0, '00:01:30:00', 98000000, '20251106120000'),
 ('CLIPS/CLIP_002', 2, 3, 0, '00:00:45:12', 41000000, '20251107120000'),
 ('CLIPS/CLIP_003', 1, 3, 0, '01:12:03:24', 8100000000, '20251108120000'),
 ('GO1080p25', 2, 3, 0, '00:00:12:00', 12000000, '20251009120000'),
 ('NEWS/HEADLINES_2025-12-10', 1, 3, 0, '00:02:00:00', 130000000, '20251210120000'),
 ('SPEED', 1, 3, 0, '00:00:20:00', 22000000, '20251010120000'),
 ('LOWER3RD', 1, 5, 0, '', -1, NULL),
 ('NEWS/BREAKING', 1, 5, 0, '', -1, NULL),
 ('NEWS/TICKER', 2, 5, 0, '', -1, NULL),
 ('SCOREBUG', 2, 5, 0, '', -1, NULL),
 ('ELECTION_RESULTS', 1, 2, 0, '', -1, NULL),
 ('SCORES', 2, 2, 0, '', -1, NULL);

DELETE FROM Preset;
INSERT INTO Preset (Id, Name, Value) VALUES
 (1, 'Opening', '<items/>'),
 (2, 'Lower third + logo', '<items/>'),
 (3, 'Weather', '<items/>');
