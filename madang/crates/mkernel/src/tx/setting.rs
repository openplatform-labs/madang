use super::Tx;
use crate::domain::field;
use crate::vals;
use mbase::Res;

/// Settings of the whole installation, as text by key. Anyone's code may read and write them, so an action that changes
/// one has to be limited to a group.
impl Tx<'_> {
    pub fn setting(&mut self, key: &str) -> Res<Option<String>> {
        self.sudo(|tx| match tx.find("ir.setting", field("key").eq(key))? {
            Some(found) => tx.text("ir.setting", found, "value").map(Some),
            None => Ok(None),
        })
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Res<()> {
        self.sudo(|tx| match tx.find("ir.setting", field("key").eq(key))? {
            Some(found) => tx.set("ir.setting", found, "value", value),
            None => {
                tx.create("ir.setting", vals! { "key" => key, "value" => value })?;
                Ok(())
            }
        })
    }
}
