//! The settings database and the recent list in each kind of profile.

use caspar_rundown_io::Store;

use crate::places;
use crate::rundowns::World;

// difference: db/long-database-paths-open-windows
#[test]
fn settings_and_recent_rundowns_survive_a_restart() {
    places::each(|_place, folder| {
        let recent = format!("{}/Ünïcode 🎬 100% & it's.xml", folder.qt);
        {
            let world = World::new(folder);
            world.database.insert_open_recent(&recent);
            world
                .database
                .update_configuration(&caspar_db::models::ConfigurationModel::new(
                    0,
                    "AsRunFolder",
                    folder.qt.clone(),
                ));
        }
        let world = World::new(folder);
        assert_eq!(world.database.open_recent(), [recent]);
        assert_eq!(world.database.config("AsRunFolder"), folder.qt);
    });
}
