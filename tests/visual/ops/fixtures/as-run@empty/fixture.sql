-- Written by make_fixtures.py.
DELETE FROM Configuration WHERE Name IN ('HideWhatsNew', 'AsRunFolder');
INSERT INTO Configuration (Name, Value) VALUES ('HideWhatsNew', 'true');
INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath)
  VALUES ('Main', '127.0.0.1', 59999, '', '', 'Studio A', '', 'No', 3, 'PAL,PAL,PAL', 0, 0, '', '', '');
INSERT INTO Configuration (Name, Value) VALUES ('AsRunFolder', '/tmp/caspar-visual/as-run@empty/AsRun');
