//! Roles of packages (`roles/<name>.toml`): a title and a list of permission atoms that
//! the platform knows. A workspace gives them to members and positions (docs/013).

use std::path::Path;

use super::loader::{read_toml, Loader};
use super::manifest::RoleFile;
use super::registry::Role;
use crate::access::atoms;

impl Loader {
    pub(super) fn load_role(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: RoleFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        if f.permissions.is_empty() {
            return Err("a role needs at least one permission".into());
        }
        for (n, p) in f.permissions.iter().enumerate() {
            if !atoms::known(p) {
                return Err(format!("unknown permission `{p}`"));
            }
            if f.permissions[..n].contains(p) {
                return Err(format!("permission `{p}` is listed twice"));
            }
        }
        self.reg.roles.insert(
            id.to_string(),
            Role {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                permissions: f.permissions,
            },
        );
        Ok(())
    }
}
