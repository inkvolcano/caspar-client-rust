-- The one data fixture for tests/visual/settings, applied by capture.sh to a
-- database the original client made. @ROOT@ is the folder that holds the fixture home and the server folder.
DELETE FROM Device;
INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath)
VALUES ('Studio A', '127.0.0.1', 5250, '', '', 'Main playout', '2.4.3', 'No', 2, '1080i5000,1080i5000', 2, 0, '', '', '@ROOT@/server');
INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath)
VALUES ('Studio B', '127.0.0.2', 5251, 'operator', 'secret', 'Backup', '2.4.3', 'Yes', 1, '1080p5000', 0, 1, '', '', '');
DELETE FROM OscOutput;
INSERT INTO OscOutput (Name, Address, Port, Description) VALUES ('Lighting desk', '10.0.0.30', 6250, 'Cues to lighting');
INSERT INTO OscOutput (Name, Address, Port, Description) VALUES ('Graphics', '10.0.0.31', 6251, '');
UPDATE Configuration SET Value = 'true' WHERE Name = 'HideWhatsNew';
