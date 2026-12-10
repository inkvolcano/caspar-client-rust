#!/usr/bin/env python3
"""Point a client database at the scripted server and set configuration rows.

    seed.py DATABASE AMCP_PORT Name=Value ...

The same rows tests/visual/window-chrome/capture.py writes on Linux: one
server, Server, on 127.0.0.1:AMCP_PORT (oracle/smoke/fake_server.py), and
each Name=Value in the Configuration table (Theme=Flat, HideWhatsNew=true...).
"""
import sqlite3
import sys


def main():
    db_path, port = sys.argv[1], int(sys.argv[2])
    rows = dict(arg.split("=", 1) for arg in sys.argv[3:])
    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (port,))
    for name, value in rows.items():
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()


if __name__ == "__main__":
    main()
