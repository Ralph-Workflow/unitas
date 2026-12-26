pub mod style;

mod layout;
mod render;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;

use unitas_render::CanvasUiItem;

pub use self::style::{
    Align, CascadeInput, DisplayStyle, ElementKind, FlexDirection, Justify, StyleBlock,
    StyleProperty, StyleRule, StyleSelector, StyleSheet,
};

use self::style::resolve_style;

#[derive(Debug, Clone, PartialEq)]
pub struct VisualTreeNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub kind: ElementKind,
    pub name: String,
    pub classes: Vec<String>,
    pub text: Option<String>,
    pub inline_style: StyleBlock,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VisualTreeAsset {
    pub nodes: Vec<VisualTreeNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiToolkitError {
    MissingDocument(u64),
    MissingElement(u64),
    InvalidTree(String),
}

impl fmt::Display for UiToolkitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDocument(doc_id) => {
                write!(formatter, "ui toolkit document {doc_id} does not exist")
            }
            Self::MissingElement(element_id) => {
                write!(formatter, "ui toolkit element {element_id} does not exist")
            }
            Self::InvalidTree(message) => {
                write!(formatter, "invalid ui toolkit visual tree: {message}")
            }
        }
    }
}

impl std::error::Error for UiToolkitError {}

pub(crate) struct Element {
    pub(crate) document: u64,
    pub(crate) parent: Option<u64>,
    pub(crate) kind: ElementKind,
    pub(crate) name: String,
    pub(crate) classes: Vec<String>,
    pub(crate) text: Option<String>,
    pub(crate) inline_style: StyleBlock,
    pub(crate) children: Vec<u64>,
}

pub(crate) struct Document {
    pub(crate) entity_id: u64,
    pub(crate) sorting_order: i32,
    pub(crate) root: Option<u64>,
    pub(crate) rules: Vec<StyleRule>,
    pub(crate) node_elements: HashMap<u32, u64>,
}

struct LayoutCache {
    viewport: [f32; 2],
    dirty: bool,
    rects: HashMap<u64, [f32; 4]>,
    styles: HashMap<u64, StyleBlock>,
    clips: HashMap<u64, Option<[f32; 4]>>,
    order: Vec<u64>,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self {
            viewport: [0.0, 0.0],
            dirty: true,
            rects: HashMap::new(),
            styles: HashMap::new(),
            clips: HashMap::new(),
            order: Vec::new(),
        }
    }
}

impl LayoutCache {
    fn rebuild(
        &mut self,
        documents: &HashMap<u64, Document>,
        elements: &HashMap<u64, Element>,
        viewport: [f32; 2],
    ) {
        self.viewport = viewport;
        self.dirty = false;
        self.rects.clear();
        self.styles.clear();
        self.clips.clear();
        self.order.clear();
        let mut doc_ids: Vec<u64> = documents.keys().copied().collect();
        doc_ids.sort_unstable();
        doc_ids.sort_by_key(|doc_id| {
            let sorting_order = documents
                .get(doc_id)
                .map(|document| document.sorting_order)
                .unwrap_or(0);
            (sorting_order, *doc_id)
        });
        for doc_id in doc_ids {
            let Some(document) = documents.get(&doc_id) else {
                continue;
            };
            let Some(root) = document.root else {
                continue;
            };
            for (id, element) in elements {
                if element.document != doc_id {
                    continue;
                }
                let style = resolve_style(&CascadeInput {
                    kind: element.kind,
                    name: &element.name,
                    classes: &element.classes,
                    inline: &element.inline_style,
                    rules: &document.rules,
                });
                self.styles.insert(*id, style);
            }
            layout::layout_tree(
                elements,
                &self.styles,
                root,
                viewport,
                &mut self.rects,
                &mut self.clips,
                &mut self.order,
            );
        }
    }
}

pub struct UiToolkitWorld {
    documents: HashMap<u64, Document>,
    elements: HashMap<u64, Element>,
    next_element_id: u64,
    layout_cache: RefCell<LayoutCache>,
}

impl Default for UiToolkitWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl UiToolkitWorld {
    pub fn new() -> Self {
        Self {
            documents: HashMap::new(),
            elements: HashMap::new(),
            next_element_id: 1,
            layout_cache: RefCell::new(LayoutCache::default()),
        }
    }

    pub fn create_document(&mut self, doc_id: u64, entity_id: u64, sorting_order: i32) -> u64 {
        self.elements
            .retain(|_, element| element.document != doc_id);
        let document = Document {
            entity_id,
            sorting_order,
            root: None,
            rules: Vec::new(),
            node_elements: HashMap::new(),
        };
        let _previous = self.documents.insert(doc_id, document);
        self.mark_dirty();
        doc_id
    }

    pub fn add_style_sheet(&mut self, doc_id: u64, sheet: &StyleSheet) {
        {
            let Some(document) = self.documents.get_mut(&doc_id) else {
                return;
            };
            document.rules.extend(sheet.rules.iter().cloned());
        }
        self.mark_dirty();
    }

    pub fn load_visual_tree(
        &mut self,
        doc_id: u64,
        tree: &VisualTreeAsset,
    ) -> Result<(), UiToolkitError> {
        if !self.documents.contains_key(&doc_id) {
            return Err(UiToolkitError::MissingDocument(doc_id));
        }
        let mut nodes: HashMap<u32, &VisualTreeNode> = HashMap::new();
        for node in &tree.nodes {
            if nodes.insert(node.id, node).is_some() {
                return Err(UiToolkitError::InvalidTree(format!(
                    "duplicate visual tree node {}",
                    node.id
                )));
            }
        }
        let mut roots: Vec<u32> = Vec::new();
        for node in &tree.nodes {
            match node.parent {
                None => roots.push(node.id),
                Some(parent) => {
                    if !nodes.contains_key(&parent) {
                        return Err(UiToolkitError::InvalidTree(format!(
                            "visual tree node {} references unknown parent {parent}",
                            node.id
                        )));
                    }
                }
            }
        }
        if roots.len() > 1 {
            return Err(UiToolkitError::InvalidTree(
                "visual tree has more than one root".to_string(),
            ));
        }
        for node in &tree.nodes {
            let mut seen: HashSet<u32> = HashSet::new();
            let mut current = node.id;
            loop {
                if !seen.insert(current) {
                    return Err(UiToolkitError::InvalidTree(format!(
                        "visual tree node {current} has a parent cycle"
                    )));
                }
                let Some(parent) = nodes.get(&current).and_then(|node| node.parent) else {
                    break;
                };
                current = parent;
            }
        }

        self.elements
            .retain(|_, element| element.document != doc_id);
        let base = self.next_element_id;
        self.next_element_id += tree.nodes.len() as u64;
        let mapping: HashMap<u32, u64> = tree
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id, base + index as u64))
            .collect();
        let created: Vec<(u64, Element)> = tree
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let element = Element {
                    document: doc_id,
                    parent: None,
                    kind: node.kind,
                    name: node.name.clone(),
                    classes: node.classes.clone(),
                    text: node.text.clone(),
                    inline_style: node.inline_style.clone(),
                    children: Vec::new(),
                };
                (base + index as u64, element)
            })
            .collect();
        self.elements.extend(created);
        for node in &tree.nodes {
            let Some(element_id) = mapping.get(&node.id).copied() else {
                continue;
            };
            match node.parent {
                None => {
                    if let Some(document) = self.documents.get_mut(&doc_id) {
                        document.root = Some(element_id);
                    }
                }
                Some(parent_node) => {
                    let Some(parent_id) = mapping.get(&parent_node).copied() else {
                        continue;
                    };
                    if let Some(parent) = self.elements.get_mut(&parent_id) {
                        parent.children.push(element_id);
                    }
                    if let Some(element) = self.elements.get_mut(&element_id) {
                        element.parent = Some(parent_id);
                    }
                }
            }
        }
        if let Some(document) = self.documents.get_mut(&doc_id) {
            document.node_elements = mapping;
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn create_element(
        &mut self,
        doc_id: u64,
        parent: Option<u64>,
        kind: ElementKind,
        name: &str,
    ) -> u64 {
        let root = match self.documents.get(&doc_id) {
            Some(document) => document.root,
            None => return 0,
        };
        let parent_id = match parent {
            Some(candidate) => {
                let Some(element) = self.elements.get(&candidate) else {
                    return 0;
                };
                if element.document != doc_id {
                    return 0;
                }
                Some(candidate)
            }
            None => root,
        };
        let element_id = self.next_element_id;
        self.next_element_id += 1;
        let element = Element {
            document: doc_id,
            parent: parent_id,
            kind,
            name: name.to_string(),
            classes: Vec::new(),
            text: None,
            inline_style: StyleBlock::default(),
            children: Vec::new(),
        };
        let _previous = self.elements.insert(element_id, element);
        match parent_id {
            Some(parent) => {
                if let Some(parent) = self.elements.get_mut(&parent) {
                    parent.children.push(element_id);
                }
            }
            None => {
                if let Some(document) = self.documents.get_mut(&doc_id) {
                    document.root = Some(element_id);
                }
            }
        }
        self.mark_dirty();
        element_id
    }

    pub fn set_text(&mut self, elem_id: u64, text: &str) -> Result<(), UiToolkitError> {
        let Some(element) = self.elements.get_mut(&elem_id) else {
            return Err(UiToolkitError::MissingElement(elem_id));
        };
        element.text = Some(text.to_string());
        self.mark_dirty();
        Ok(())
    }

    pub fn add_class(&mut self, elem_id: u64, class_name: &str) -> Result<(), UiToolkitError> {
        let Some(element) = self.elements.get_mut(&elem_id) else {
            return Err(UiToolkitError::MissingElement(elem_id));
        };
        if !element.classes.iter().any(|class| class == class_name) {
            element.classes.push(class_name.to_string());
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn set_style_f32(
        &mut self,
        elem_id: u64,
        property: StyleProperty,
        value: f32,
    ) -> Result<(), UiToolkitError> {
        let Some(element) = self.elements.get_mut(&elem_id) else {
            return Err(UiToolkitError::MissingElement(elem_id));
        };
        match property {
            StyleProperty::Width => element.inline_style.width = Some(value),
            StyleProperty::Height => element.inline_style.height = Some(value),
            StyleProperty::FlexGrow => element.inline_style.flex_grow = Some(value),
            StyleProperty::FontSize => element.inline_style.font_size = Some(value),
            StyleProperty::BorderWidth => element.inline_style.border_width = Some(value),
            StyleProperty::Opacity => element.inline_style.opacity = Some(value),
            StyleProperty::BackgroundColor | StyleProperty::Color | StyleProperty::BorderColor => {
                return Err(UiToolkitError::InvalidTree(format!(
                    "style property {property:?} is not a scalar value"
                )));
            }
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn set_style_color(
        &mut self,
        elem_id: u64,
        property: StyleProperty,
        value: [f32; 4],
    ) -> Result<(), UiToolkitError> {
        let Some(element) = self.elements.get_mut(&elem_id) else {
            return Err(UiToolkitError::MissingElement(elem_id));
        };
        match property {
            StyleProperty::BackgroundColor => element.inline_style.background_color = Some(value),
            StyleProperty::Color => element.inline_style.color = Some(value),
            StyleProperty::BorderColor => element.inline_style.border_color = Some(value),
            StyleProperty::Width
            | StyleProperty::Height
            | StyleProperty::FlexGrow
            | StyleProperty::FontSize
            | StyleProperty::BorderWidth
            | StyleProperty::Opacity => {
                return Err(UiToolkitError::InvalidTree(format!(
                    "style property {property:?} is not a color value"
                )));
            }
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn document_entity(&self, doc_id: u64) -> Option<u64> {
        self.documents
            .get(&doc_id)
            .map(|document| document.entity_id)
    }

    pub fn document_root(&self, doc_id: u64) -> Option<u64> {
        self.documents
            .get(&doc_id)
            .and_then(|document| document.root)
    }

    pub fn element_for_node(&self, doc_id: u64, node_id: u32) -> Option<u64> {
        self.documents
            .get(&doc_id)
            .and_then(|document| document.node_elements.get(&node_id).copied())
    }

    pub fn element_text(&self, elem_id: u64) -> Option<String> {
        self.elements
            .get(&elem_id)
            .and_then(|element| element.text.clone())
    }

    pub fn query_element(
        &self,
        root_id: u64,
        name: &str,
        class: &str,
        kind: Option<ElementKind>,
    ) -> Option<u64> {
        let mut stack = vec![root_id];
        while let Some(id) = stack.pop() {
            let Some(element) = self.elements.get(&id) else {
                continue;
            };
            if matches_query(element, name, class, kind) {
                return Some(id);
            }
            for child in element.children.iter().rev() {
                stack.push(*child);
            }
        }
        None
    }

    pub fn element_rect(&self, elem_id: u64) -> Option<[f32; 4]> {
        let viewport = self.layout_cache.borrow().viewport;
        self.ensure_layout(viewport);
        self.layout_cache.borrow().rects.get(&elem_id).copied()
    }

    pub fn emit_canvas_ui_items(&self, viewport: [f32; 2]) -> Vec<CanvasUiItem> {
        self.ensure_layout(viewport);
        let cache = self.layout_cache.borrow();
        render::emit_items(
            &self.elements,
            &cache.styles,
            &cache.rects,
            &cache.clips,
            &cache.order,
        )
    }

    pub fn dispatch_pointer_click(&mut self, viewport: [f32; 2], pos: [f32; 2]) -> Vec<u64> {
        self.ensure_layout(viewport);
        let cache = self.layout_cache.borrow();
        let Some(target) = render::hit_test(&cache.rects, &cache.clips, &cache.order, pos) else {
            return Vec::new();
        };
        let mut chain = vec![target];
        let mut current = target;
        while let Some(parent) = self
            .elements
            .get(&current)
            .and_then(|element| element.parent)
        {
            chain.push(parent);
            current = parent;
        }
        chain
    }

    fn mark_dirty(&mut self) {
        self.layout_cache.borrow_mut().dirty = true;
    }

    fn ensure_layout(&self, viewport: [f32; 2]) {
        let mut cache = self.layout_cache.borrow_mut();
        if !cache.dirty && cache.viewport == viewport {
            return;
        }
        cache.rebuild(&self.documents, &self.elements, viewport);
    }
}

fn matches_query(element: &Element, name: &str, class: &str, kind: Option<ElementKind>) -> bool {
    if !name.is_empty() && element.name != name {
        return false;
    }
    if !class.is_empty() && !element.classes.iter().any(|value| value == class) {
        return false;
    }
    match kind {
        Some(kind) => element.kind == kind,
        None => true,
    }
}
