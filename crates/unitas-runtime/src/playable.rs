//! The runtime's hosted playable graphs.
//!
//! The animation crate owns the graph itself; this module owns the runtime's
//! registry of hosted graphs and the ids the C ABI hands out for their nodes
//! and outputs.

use std::collections::BTreeMap;
use unitas_animation::AnimationClip;
use unitas_animation::playable::{
    AnimationClipPlayable, AnimationMixerPlayable, DirectorUpdateMode, PlayableError,
    PlayableGraph, PlayableHandle, PlayableOutputHandle,
};
use unitas_core::EntityId;

/// One animation output of a hosted graph and the entity its pose drives.
#[derive(Clone, Debug)]
pub struct HostedOutput {
    handle: PlayableOutputHandle,
    name: String,
    target: EntityId,
}

impl HostedOutput {
    pub fn handle(&self) -> PlayableOutputHandle {
        self.handle
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn target(&self) -> EntityId {
        self.target
    }
}

/// One hosted graph: the graph, the node ids the ABI hands out, and the
/// outputs that bind a pose to a scene-graph entity.
pub struct HostedGraph {
    graph: PlayableGraph,
    playables: BTreeMap<u64, PlayableHandle>,
    outputs: Vec<HostedOutput>,
    next_playable_id: u64,
    next_output_id: u64,
}

impl HostedGraph {
    fn new(name: &str) -> Self {
        Self {
            graph: PlayableGraph::new(name),
            playables: BTreeMap::new(),
            outputs: Vec::new(),
            next_playable_id: 1,
            next_output_id: 1,
        }
    }

    pub fn graph(&self) -> &PlayableGraph {
        &self.graph
    }

    pub fn graph_mut(&mut self) -> &mut PlayableGraph {
        &mut self.graph
    }

    pub fn outputs(&self) -> &[HostedOutput] {
        &self.outputs
    }

    /// The pose the output drives, empty when the output is gone.
    pub fn pose(&self, output: &HostedOutput) -> &[unitas_animation::SampledBinding] {
        self.graph.output_pose(output.handle)
    }

    pub fn create_clip(&mut self, clip: AnimationClip) -> u64 {
        let handle = AnimationClipPlayable::create(&mut self.graph, clip).handle();
        self.register_playable(handle)
    }

    pub fn create_mixer(&mut self, input_count: u32) -> u64 {
        let handle = AnimationMixerPlayable::create(&mut self.graph, input_count as usize).handle();
        self.register_playable(handle)
    }

    pub fn create_output(&mut self, name: &str, source: u64, target: EntityId) -> Option<u64> {
        let source = self.playables.get(&source).copied()?;
        let handle = self.graph.create_output(name, source).ok()?;
        let id = self.next_output_id;
        self.next_output_id += 1;
        self.outputs.push(HostedOutput {
            handle,
            name: name.to_string(),
            target,
        });
        Some(id)
    }

    pub fn connect(
        &mut self,
        source: u64,
        source_port: u32,
        destination: u64,
        destination_port: u32,
        weight: f32,
    ) -> Result<(), PlayableError> {
        let (Some(source), Some(destination)) = (
            self.playables.get(&source).copied(),
            self.playables.get(&destination).copied(),
        ) else {
            return Err(PlayableError::UnknownPlayable);
        };
        self.graph.connect(
            source,
            source_port,
            destination,
            destination_port,
            weight,
        )
    }

    pub fn set_input_weight(
        &mut self,
        destination: u64,
        destination_port: u32,
        weight: f32,
    ) -> Result<(), PlayableError> {
        let Some(destination) = self.playables.get(&destination).copied() else {
            return Err(PlayableError::UnknownPlayable);
        };
        self.graph
            .set_input_weight(destination, destination_port, weight)
    }

    pub fn set_time_update_mode(&mut self, mode: DirectorUpdateMode) {
        self.graph.set_time_update_mode(mode);
    }

    pub fn time_update_mode(&self) -> DirectorUpdateMode {
        self.graph.time_update_mode()
    }

    pub fn play(&mut self) {
        self.graph.play();
    }

    pub fn stop(&mut self) {
        self.graph.stop();
    }

    pub fn is_playing(&self) -> bool {
        self.graph.is_playing()
    }

    pub fn destroy(&mut self) {
        self.graph.destroy();
    }

    /// Advances the graph by the delta its time update mode selects, then
    /// refreshes its output poses.
    pub fn advance(&mut self, scaled_delta: f64, unscaled_delta: f64) {
        let delta = match self.graph.time_update_mode() {
            DirectorUpdateMode::GameTime => scaled_delta,
            DirectorUpdateMode::UnscaledGameTime | DirectorUpdateMode::DspClock => unscaled_delta,
            DirectorUpdateMode::Manual => 0.0,
        };
        self.graph.evaluate(delta);
    }

    /// Evaluates the graph with an explicit delta, the way a manual
    /// evaluation drives a graph whose time update mode is manual.
    pub fn evaluate(&mut self, delta_seconds: f64) {
        self.graph.evaluate(delta_seconds);
    }

    fn register_playable(&mut self, handle: PlayableHandle) -> u64 {
        let id = self.next_playable_id;
        self.next_playable_id += 1;
        self.playables.insert(id, handle);
        id
    }
}

/// The runtime's hosted playable graphs.
pub struct PlayableWorld {
    graphs: BTreeMap<u64, HostedGraph>,
    next_graph_id: u64,
}

impl Default for PlayableWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayableWorld {
    pub fn new() -> Self {
        Self {
            graphs: BTreeMap::new(),
            next_graph_id: 1,
        }
    }

    pub fn create_graph(&mut self, name: &str) -> u64 {
        let id = self.next_graph_id;
        self.next_graph_id += 1;
        self.graphs.insert(id, HostedGraph::new(name));
        id
    }

    pub fn destroy_graph(&mut self, graph_id: u64) -> bool {
        let Some(mut graph) = self.graphs.remove(&graph_id) else {
            return false;
        };
        graph.destroy();
        true
    }

    pub fn graph(&self, graph_id: u64) -> Option<&HostedGraph> {
        self.graphs.get(&graph_id)
    }

    pub fn graph_mut(&mut self, graph_id: u64) -> Option<&mut HostedGraph> {
        self.graphs.get_mut(&graph_id)
    }

    pub fn graphs(&self) -> impl Iterator<Item = &HostedGraph> {
        self.graphs.values()
    }

    /// Advances every hosted graph by the delta its time update mode selects.
    pub fn advance(&mut self, scaled_delta: f64, unscaled_delta: f64) {
        for graph in self.graphs.values_mut() {
            graph.advance(scaled_delta, unscaled_delta);
        }
    }
}
