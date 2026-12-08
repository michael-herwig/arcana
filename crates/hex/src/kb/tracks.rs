//! `kb lint`: track report headers under the common dir's `hex/tracks/`.

use std::path::Path;

use crate::report::{Level, Report};
use crate::rundir::{RunDir, RunDirError, common_dir};
use crate::track::report::{DIR, read_entries};

const CHECK: &str = "track-header";

/// Reports every malformed header under `<common dir>/hex/tracks/<goal>/`.
/// A repository without that directory has nothing to check.
pub(super) fn check_tracks(root: &Path, rep: &mut Report) {
    let Ok(common) = common_dir(root) else {
        return;
    };
    let goals = match RunDir::open(&common, false).and_then(|run| run.list(&[DIR])) {
        Ok(goals) => goals,
        Err(RunDirError::Missing(_)) => return,
        Err(error) => {
            rep.add(Level::Error, CHECK, "hex/tracks", None, &error.to_string());
            return;
        }
    };
    for goal in goals {
        let entries = match read_entries(&common, &goal) {
            Ok(entries) => entries,
            Err(error) => {
                let at = format!("hex/{DIR}/{goal}");
                rep.add(Level::Error, CHECK, &at, None, &error.to_string());
                continue;
            }
        };
        for entry in entries {
            if let Err(why) = entry.parsed {
                let at = format!("hex/{DIR}/{goal}/{}.md", entry.track);
                rep.add(Level::Error, CHECK, &at, None, &why.to_string());
            }
        }
    }
}
