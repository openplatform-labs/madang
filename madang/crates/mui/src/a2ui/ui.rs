use super::pointer::assign;
use super::props::Component;
use super::value::{At, Wire};
use super::word::SurfaceId;
use mbase::Json;

/// A component that was added to a `Ui` and waits for a parent. It can't be copied, so it gets one parent.
#[derive(Debug, PartialEq)]
#[must_use = "a component without a parent is never shown"]
pub struct Id(String);

impl Wire for Id {
    fn json(&self) -> Json {
        Json::from(self.0.as_str())
    }
}

/// Collects the components of a surface from the leaves up, together with the data that they show.
///
/// ```text
/// let mut ui = Ui::new();
/// let title = ui.put(At::new("/title"), order_name);
/// let header = ui.add("header", PageHeader::new(title));
/// ui.surface(SurfaceId::Main, Column::new(vec![header]))
/// ```
#[derive(Debug)]
pub struct Ui {
    parts: Vec<(String, Json)>,
    data: Json,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui {
            parts: Vec::new(),
            data: Json::Obj(Vec::new()),
        }
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui::default()
    }

    /// The protocol takes only names like those of a program, so `order_id.date` becomes `order_id_date`. If the name is
    /// taken, the component gets the next free one: `field`, `field_2`.
    pub fn add<C: Component>(&mut self, name: &str, component: C) -> Id {
        let name = name.replace(|c: char| !c.is_alphanumeric(), "_");
        let mut id = name.clone();
        let mut count = 1usize;
        while id == "root" || self.parts.iter().any(|(taken, _)| *taken == id) {
            count = count.saturating_add(1);
            id = format!("{name}_{count}");
        }
        let json = component.into_props().json(&id);
        self.parts.push((id.clone(), json));
        Id(id)
    }

    /// Puts a value into the data model and gives its place, for the component that shows it.
    pub fn put<T: Wire>(&mut self, at: At<T>, value: T) -> At<T> {
        assign(&mut self.data, at.path(), value.json());
        at
    }

    /// Puts all that is on another surface below one component, with its data at `/name`. `None` if there is no such surface
    /// in the text.
    pub fn embed(&mut self, name: &str, text: &str) -> Option<Id> {
        let message = Json::parse(text).ok()?;
        let surface = message.get("createSurface")?;
        for part in surface.get("components")?.as_arr()? {
            let id = part.get("id")?.as_str()?;
            self.parts.push((inside(name, id), moved(name, part)));
        }
        let data = surface.get("dataModel").cloned();
        assign(
            &mut self.data,
            &format!("/{name}"),
            data.unwrap_or(Json::Null),
        );
        Some(Id(inside(name, "root")))
    }

    /// The finished surface with its outermost component.
    pub fn surface<C: Component>(self, surface: SurfaceId, root: C) -> Surface {
        let mut components = vec![root.into_props().json("root")];
        components.extend(self.parts.into_iter().map(|(_, json)| json));
        Surface {
            id: surface,
            components,
            data: self.data,
            sends_data: false,
        }
    }
}

fn inside(name: &str, id: &str) -> String {
    format!("{name}__{id}")
}

/// A component, or a part of one, with the names and the places that it has below `name`.
fn moved(name: &str, value: &Json) -> Json {
    match value {
        Json::Arr(items) => Json::Arr(items.iter().map(|item| moved(name, item)).collect()),
        Json::Obj(fields) => {
            let fields = fields.iter().map(|(key, value)| {
                let value = match (key.as_str(), value) {
                    ("id" | "child" | "componentId", Json::Str(id)) => Json::Str(inside(name, id)),
                    ("children", Json::Arr(ids)) => Json::Arr(
                        ids.iter()
                            .map(|id| Json::Str(inside(name, id.as_str().unwrap_or_default())))
                            .collect(),
                    ),
                    ("path" | "@path", Json::Str(path)) => {
                        Json::Str(format!("/{name}/{}", path.trim_start_matches('/')))
                    }
                    _ => moved(name, value),
                };
                (key.clone(), value)
            });
            Json::Obj(fields.collect())
        }
        other => other.clone(),
    }
}

/// Everything of a surface that `createSurface` needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub id: SurfaceId,
    pub components: Vec<Json>,
    pub data: Json,
    /// Whether each request carries the data model of this surface. Forms and dialogs need it.
    pub sends_data: bool,
}

impl Surface {
    pub fn sends_data(mut self) -> Surface {
        self.sends_data = true;
        self
    }
}
