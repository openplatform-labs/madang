use super::value::Wire;
use mbase::Json;

/// A component that a `Ui` can take in.
pub trait Component {
    fn into_props(self) -> Props;
}

/// The name and the properties of a component on their way into a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    name: &'static str,
    fields: Vec<(String, Json)>,
}

impl Props {
    pub fn new(name: &'static str) -> Props {
        Props {
            name,
            fields: Vec::new(),
        }
    }

    /// A property that is set again gets the new value.
    pub fn put<T: Wire>(&mut self, key: &str, value: &T) {
        self.fields.retain(|(name, _)| name != key);
        self.fields.push((key.to_string(), value.json()));
    }

    pub fn has(&self, key: &str) -> bool {
        self.fields.iter().any(|(name, _)| name == key)
    }

    pub fn json(self, id: &str) -> Json {
        let mut fields = vec![
            ("id".to_string(), Json::from(id)),
            ("component".to_string(), Json::from(self.name)),
        ];
        fields.extend(self.fields);
        Json::Obj(fields)
    }
}

/// Writes the type of a component: `new` takes what the catalog requires, in the order given here, and each other
/// property has a method. The text is the name in the catalog.
macro_rules! components {
    ($(
        $(#[$doc:meta])*
        $name:ident = $component:literal ($($letter:ident $must:ident: $must_type:ty = $must_key:literal),+) {
            $($(#[$note:meta])* $may:ident: $may_type:ty = $may_key:literal,)*
        }
    )*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, PartialEq)]
            pub struct $name($crate::a2ui::Props);

            impl $name {
                pub fn new<$($letter: Into<$must_type>),+>($($must: $letter),+) -> $name {
                    let mut props = $crate::a2ui::Props::new($component);
                    $(
                        let $must: $must_type = $must.into();
                        props.put($must_key, &$must);
                    )+
                    $name(props)
                }

                $(
                    $(#[$note])*
                    pub fn $may<V: Into<$may_type>>(mut self, value: V) -> $name {
                        let value: $may_type = value.into();
                        self.0.put($may_key, &value);
                        self
                    }
                )*
            }

            impl $crate::a2ui::Component for $name {
                fn into_props(self) -> $crate::a2ui::Props {
                    self.0
                }
            }
        )*
    };
}

pub(crate) use components;
