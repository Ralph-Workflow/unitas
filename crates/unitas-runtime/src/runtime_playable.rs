//! The runtime's playable-graph operations: the graph registry the C ABI
//! drives, and the pose application that writes a graph's output onto the
//! scene-graph entities the outputs are bound to.

use unitas_animation::AnimationClip;
use unitas_animation::playable::DirectorUpdateMode;
use unitas_core::EntityId;
use crate::animation::apply_transform_property;
use crate::runtime::Runtime;

/// The time update modes the C ABI names, in the order the managed side
/// declares them.
pub(crate) fn director_update_mode_of(code: u8) -> Option<DirectorUpdateMode> {
    match code {
        0 => Some(DirectorUpdateMode::DspClock),
        1 => Some(DirectorUpdateMode::GameTime),
        2 => Some(DirectorUpdateMode::UnscaledGameTime),
        3 => Some(DirectorUpdateMode::Manual),
        _ => None,
    }
}

impl Runtime {
    pub(crate) fn playable_graph_create(&mut self, name: &str) -> u64 {
        self.playable.create_graph(name)
    }

    pub(crate) fn playable_graph_destroy(&mut self, graph_id: u64) -> bool {
        self.playable.destroy_graph(graph_id)
    }

    pub(crate) fn playable_graph_play(&mut self, graph_id: u64) -> bool {
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph.play();
        true
    }

    pub(crate) fn playable_graph_stop(&mut self, graph_id: u64) -> bool {
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph.stop();
        true
    }

    pub(crate) fn playable_graph_is_playing(&mut self, graph_id: u64) -> Option<bool> {
        self.playable
            .graph(graph_id)
            .map(|graph| graph.is_playing())
    }

    /// Evaluates one graph with an explicit delta and applies its output
    /// poses, the way a manual evaluation drives a graph.
    pub(crate) fn playable_graph_evaluate(&mut self, graph_id: u64, delta_seconds: f64) -> bool {
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph.evaluate(delta_seconds);
        self.apply_playable_graph_poses();
        true
    }

    pub(crate) fn playable_graph_set_time_update_mode(&mut self, graph_id: u64, code: u8) -> bool {
        let Some(mode) = director_update_mode_of(code) else {
            return false;
        };
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph.set_time_update_mode(mode);
        true
    }

    pub(crate) fn playable_create_clip(&mut self, graph_id: u64, clip: AnimationClip) -> u64 {
        self.playable
            .graph_mut(graph_id)
            .map_or(0, |graph| graph.create_clip(clip))
    }

    pub(crate) fn playable_create_mixer(&mut self, graph_id: u64, input_count: u32) -> u64 {
        self.playable
            .graph_mut(graph_id)
            .map_or(0, |graph| graph.create_mixer(input_count))
    }

    pub(crate) fn playable_connect(
        &mut self,
        graph_id: u64,
        source: u64,
        source_port: u32,
        destination: u64,
        destination_port: u32,
        weight: f64,
    ) -> bool {
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph
            .connect(
                source,
                source_port,
                destination,
                destination_port,
                weight as f32,
            )
            .is_ok()
    }

    pub(crate) fn playable_set_input_weight(
        &mut self,
        graph_id: u64,
        destination: u64,
        destination_port: u32,
        weight: f64,
    ) -> bool {
        let Some(graph) = self.playable.graph_mut(graph_id) else {
            return false;
        };
        graph
            .set_input_weight(destination, destination_port, weight as f32)
            .is_ok()
    }

    pub(crate) fn playable_create_animation_output(
        &mut self,
        graph_id: u64,
        name: &str,
        source: u64,
        target: EntityId,
    ) -> u64 {
        self.playable
            .graph_mut(graph_id)
            .and_then(|graph| graph.create_output(name, source, target))
            .unwrap_or(0)
    }

    /// Advances every hosted graph by the delta its time update mode selects.
    pub(crate) fn advance_playable_graphs(&mut self, scaled_delta: f64, unscaled_delta: f64) {
        self.playable.advance(scaled_delta, unscaled_delta);
    }

    /// Writes the pose every graph output drives onto the entity the output
    /// is bound to.
    pub(crate) fn apply_playable_graph_poses(&mut self) {
        let Runtime {
            playable, scenes, ..
        } = self;
        for graph in playable.graphs() {
            for output in graph.outputs() {
                let pose = graph.pose(output);
                if pose.is_empty() {
                    continue;
                }
                let target = output.target();
                for scene in scenes.iter_mut() {
                    if !scene.graph.contains(target) {
                        continue;
                    }
                    let Some(transform) = scene.graph.transform_mut(target) else {
                        continue;
                    };
                    for binding in pose {
                        // A binding that names a child path drives another
                        // transform, not the entity the output is bound to.
                        if !binding.target.object_path.is_empty() {
                            continue;
                        }
                        let Some((property, channel)) = binding.target.parse_transform_property()
                        else {
                            continue;
                        };
                        apply_transform_property(
                            transform,
                            property,
                            channel,
                            binding.value.clone(),
                        );
                    }
                    break;
                }
            }
        }
    }
}
