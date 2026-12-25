//! Mantiene el texto de cada escalar, igual que YamlDotNet.YamlStream.
use super::Yaml;
use std::collections::HashMap;
use yaml_rust2::{
    parser::{Event, MarkedEventReceiver, Parser},
    scanner::Marker,
};
#[derive(Default)]
struct Tree {
    docs: Vec<Yaml>,
    stack: Vec<(Yaml, usize, Option<Yaml>)>,
    anchors: HashMap<usize, Yaml>,
    root: Option<Yaml>,
    error: Option<String>,
}
impl Tree {
    fn insert(&mut self, node: Yaml, anchor: usize) {
        if anchor != 0 {
            self.anchors.insert(anchor, node.clone());
        }
        if let Some((parent, _, key)) = self.stack.last_mut() {
            match parent {
                Yaml::Array(a) => a.push(node),
                Yaml::Hash(h) => {
                    if let Some(k) = key.take() {
                        if h.insert(k, node).is_some() {
                            self.error = Some("Clave YAML duplicada".into());
                        }
                    } else {
                        *key = Some(node)
                    }
                }
                _ => unreachable!(),
            }
        } else {
            self.root = Some(node);
        }
    }
}
impl MarkedEventReceiver for Tree {
    fn on_event(&mut self, event: Event, _: Marker) {
        if self.error.is_some() {
            return;
        }
        match event {
            Event::DocumentStart => {
                self.anchors.clear();
                self.root = None;
            }
            Event::DocumentEnd => {
                if let Some(root) = self.root.take() {
                    self.docs.push(root)
                }
            }
            Event::Scalar(value, _, anchor, _) => self.insert(Yaml::String(value), anchor),
            Event::Alias(anchor) => {
                if let Some(node) = self.anchors.get(&anchor).cloned() {
                    self.insert(node, 0)
                } else {
                    self.error = Some("Alias YAML sin destino resuelto".into());
                }
            }
            Event::SequenceStart(anchor, _) => {
                self.stack.push((Yaml::Array(Vec::new()), anchor, None))
            }
            Event::MappingStart(anchor, _) => {
                self.stack
                    .push((Yaml::Hash(Default::default()), anchor, None))
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let (node, anchor, _) = self.stack.pop().unwrap();
                self.insert(node, anchor);
            }
            _ => {}
        }
    }
}
pub(super) fn load(input: &str) -> Result<Vec<Yaml>, String> {
    let mut tree = Tree::default();
    Parser::new_from_str(input)
        .load(&mut tree, true)
        .map_err(|e| e.to_string())?;
    if let Some(e) = tree.error {
        Err(e)
    } else {
        Ok(tree.docs)
    }
}
