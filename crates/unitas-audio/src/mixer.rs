use std::collections::BTreeMap;

use unitas_asset::mixer_import::{MixerAsset, MixerEffectAsset};
use unitas_core::EntityId;

use crate::dsp::{Chorus, ChorusParams};
use crate::fx::{Biquad, DistortionFilter, ReverbFilter};
use crate::AudioWorld;

const OPEN_CUTOFF_HZ: f32 = 22000.0;
const GROUP_RESONANCE_Q: f32 = 1.0;
const DEFAULT_MIX_SAMPLE_RATE: u32 = 44100;
const MENU_GROUP_NAME: &str = "Menu";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixParameter {
    Volume,
    Pitch,
    LowpassCutoff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixEffectKind {
    Distortion,
    Chorus,
    Reverb,
    LowPass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MixEffect {
    Distortion {
        level: f32,
    },
    Chorus {
        delay_ms: f32,
        depth: f32,
        rate_hz: f32,
        feedback: f32,
        dry_level: f32,
        wet_level: f32,
    },
    Reverb {
        room_size: f32,
        damping: f32,
        wet_level: f32,
        dry_level: f32,
    },
    LowPass {
        cutoff_hz: f32,
        resonance_q: f32,
    },
}

impl MixEffect {
    pub fn kind(&self) -> MixEffectKind {
        match self {
            Self::Distortion { .. } => MixEffectKind::Distortion,
            Self::Chorus { .. } => MixEffectKind::Chorus,
            Self::Reverb { .. } => MixEffectKind::Reverb,
            Self::LowPass { .. } => MixEffectKind::LowPass,
        }
    }

    /// The chain entry an imported AudioMixer effect binds.
    pub fn from_asset(effect: &MixerEffectAsset) -> MixEffect {
        match *effect {
            MixerEffectAsset::Distortion { level } => MixEffect::Distortion { level },
            MixerEffectAsset::Chorus {
                delay_ms,
                depth,
                rate_hz,
                feedback,
                dry_level,
                wet_level,
            } => MixEffect::Chorus {
                delay_ms,
                depth,
                rate_hz,
                feedback,
                dry_level,
                wet_level,
            },
            MixerEffectAsset::Reverb {
                room_size,
                damping,
                wet_level,
                dry_level,
            } => MixEffect::Reverb {
                room_size,
                damping,
                wet_level,
                dry_level,
            },
            MixerEffectAsset::LowPass {
                cutoff_hz,
                resonance_q,
            } => MixEffect::LowPass {
                cutoff_hz,
                resonance_q,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixEffectChain {
    effects: Vec<MixEffect>,
}

impl MixEffectChain {
    pub fn new(effects: Vec<MixEffect>) -> Self {
        Self { effects }
    }

    pub fn effects(&self) -> &[MixEffect] {
        &self.effects
    }

    pub fn push(&mut self, effect: MixEffect) {
        self.effects.push(effect);
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    pub fn len(&self) -> usize {
        self.effects.len()
    }

    /// The chain an imported AudioMixer group binds.
    pub fn from_asset(effects: &[MixerEffectAsset]) -> MixEffectChain {
        MixEffectChain::new(effects.iter().map(MixEffect::from_asset).collect())
    }
}

/// The chain every group of an imported AudioMixer asset binds, by group name.
pub fn effect_chains_from_asset(asset: &MixerAsset) -> BTreeMap<String, MixEffectChain> {
    asset
        .groups
        .iter()
        .filter(|group| !group.effects.is_empty())
        .map(|group| {
            (
                group.name.clone(),
                MixEffectChain::from_asset(&group.effects),
            )
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixGroupDesc {
    pub name: String,
    pub parent: Option<String>,
    pub volume: f32,
    pub pitch: f32,
    pub lowpass_cutoff_hz: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixSnapshotEntryDesc {
    pub group: String,
    pub volume: Option<f32>,
    pub pitch: Option<f32>,
    pub lowpass_cutoff_hz: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixSnapshotDesc {
    pub name: String,
    pub transition_seconds: f32,
    pub entries: Vec<MixSnapshotEntryDesc>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixExposedParamDesc {
    pub name: String,
    pub group: String,
    pub parameter: MixParameter,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixGraphDesc {
    pub groups: Vec<MixGroupDesc>,
    pub snapshots: Vec<MixSnapshotDesc>,
    pub exposed: Vec<MixExposedParamDesc>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixGroupState {
    pub volume: f32,
    pub pitch: f32,
    pub lowpass_cutoff_hz: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MixerError {
    UnknownGroup(String),
    UnknownSnapshot(String),
    UnknownParameter(String),
    InvalidValue(String),
    InvalidGraph(String),
}

impl std::fmt::Display for MixerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownGroup(name) => write!(formatter, "unknown mixer group '{name}'"),
            Self::UnknownSnapshot(name) => write!(formatter, "unknown mixer snapshot '{name}'"),
            Self::UnknownParameter(name) => {
                write!(formatter, "unknown mixer parameter '{name}'")
            }
            Self::InvalidValue(detail) => write!(formatter, "invalid mixer value: {detail}"),
            Self::InvalidGraph(detail) => write!(formatter, "invalid mixer graph: {detail}"),
        }
    }
}

impl std::error::Error for MixerError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioMixerGroup {
    #[default]
    Sfx,
    Music,
    Menu,
}

impl AudioMixerGroup {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sfx => "Sfx",
            Self::Music => "Music",
            Self::Menu => MENU_GROUP_NAME,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixGroup {
    name: String,
    parent: Option<usize>,
    base_volume: f32,
    base_pitch: f32,
    base_lowpass_cutoff_hz: Option<f32>,
    effective_volume: f32,
    effective_pitch: f32,
    effective_lowpass_hz: Option<f32>,
    effects: MixEffectChain,
}

impl MixGroup {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn parent_index(&self) -> Option<usize> {
        self.parent
    }

    pub fn volume(&self) -> f32 {
        self.base_volume
    }

    pub fn pitch(&self) -> f32 {
        self.base_pitch
    }

    pub fn lowpass_cutoff_hz(&self) -> Option<f32> {
        self.base_lowpass_cutoff_hz
    }

    pub fn effective_volume(&self) -> f32 {
        self.effective_volume
    }

    pub fn effective_pitch(&self) -> f32 {
        self.effective_pitch
    }

    pub fn effective_lowpass_hz(&self) -> Option<f32> {
        self.effective_lowpass_hz
    }

    pub fn effects(&self) -> &[MixEffect] {
        self.effects.effects()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixSnapshotEntry {
    group: String,
    volume: Option<f32>,
    pitch: Option<f32>,
    lowpass_cutoff_hz: Option<f32>,
}

impl MixSnapshotEntry {
    pub fn group(&self) -> &str {
        &self.group
    }

    pub fn volume(&self) -> Option<f32> {
        self.volume
    }

    pub fn pitch(&self) -> Option<f32> {
        self.pitch
    }

    pub fn lowpass_cutoff_hz(&self) -> Option<f32> {
        self.lowpass_cutoff_hz
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixSnapshot {
    name: String,
    transition_seconds: f32,
    entries: Vec<MixSnapshotEntry>,
}

impl MixSnapshot {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn transition_seconds(&self) -> f32 {
        self.transition_seconds
    }

    pub fn entries(&self) -> &[MixSnapshotEntry] {
        &self.entries
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ExposedParam {
    group: usize,
    parameter: MixParameter,
}

#[derive(Clone, Debug, PartialEq)]
struct Transition {
    name: String,
    start_sample: u64,
    duration_samples: u64,
    from: Vec<MixGroupState>,
    to: Vec<MixGroupState>,
}

impl Transition {
    fn factor_at(&self, sample: u64) -> f32 {
        if self.duration_samples == 0 {
            return 1.0;
        }
        let elapsed = sample.saturating_sub(self.start_sample);
        let factor = elapsed as f32 / self.duration_samples as f32;
        factor.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixGraph {
    groups: Vec<MixGroup>,
    index: BTreeMap<String, usize>,
    snapshots: BTreeMap<String, MixSnapshot>,
    exposed: BTreeMap<String, ExposedParam>,
    routes: BTreeMap<u64, usize>,
    default_group: usize,
    transition: Option<Transition>,
    sample: u64,
    sample_rate: u32,
}

impl MixGraph {
    pub fn default_graph() -> MixGraph {
        let groups = vec![
            MixGroup {
                name: "Master".to_string(),
                parent: None,
                base_volume: 1.0,
                base_pitch: 1.0,
                base_lowpass_cutoff_hz: None,
                effective_volume: 1.0,
                effective_pitch: 1.0,
                effective_lowpass_hz: None,
                effects: MixEffectChain::default(),
            },
            MixGroup {
                name: "Sfx".to_string(),
                parent: Some(0),
                base_volume: 1.0,
                base_pitch: 1.0,
                base_lowpass_cutoff_hz: None,
                effective_volume: 1.0,
                effective_pitch: 1.0,
                effective_lowpass_hz: None,
                effects: MixEffectChain::default(),
            },
            MixGroup {
                name: "Music".to_string(),
                parent: Some(0),
                base_volume: 1.0,
                base_pitch: 1.0,
                base_lowpass_cutoff_hz: None,
                effective_volume: 1.0,
                effective_pitch: 1.0,
                effective_lowpass_hz: None,
                effects: MixEffectChain::default(),
            },
            MixGroup {
                name: MENU_GROUP_NAME.to_string(),
                parent: Some(0),
                base_volume: 1.0,
                base_pitch: 1.0,
                base_lowpass_cutoff_hz: None,
                effective_volume: 1.0,
                effective_pitch: 1.0,
                effective_lowpass_hz: None,
                effects: MixEffectChain::default(),
            },
        ];
        let mut graph = MixGraph {
            groups,
            index: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            exposed: BTreeMap::new(),
            routes: BTreeMap::new(),
            default_group: 1,
            transition: None,
            sample: 0,
            sample_rate: DEFAULT_MIX_SAMPLE_RATE,
        };
        graph.reindex();
        graph.recompute_effective();
        graph
    }

    pub fn from_desc(desc: MixGraphDesc) -> Result<MixGraph, MixerError> {
        Self::from_desc_with_effects(desc, &BTreeMap::new())
    }

    pub fn from_desc_with_effects(
        desc: MixGraphDesc,
        effects: &BTreeMap<String, MixEffectChain>,
    ) -> Result<MixGraph, MixerError> {
        if desc.groups.is_empty() {
            return Err(MixerError::InvalidGraph(
                "a mixer needs at least one group".to_string(),
            ));
        }
        let mut index = BTreeMap::new();
        for (position, group) in desc.groups.iter().enumerate() {
            if index.insert(group.name.clone(), position).is_some() {
                return Err(MixerError::InvalidGraph(format!(
                    "duplicate mixer group '{}'",
                    group.name
                )));
            }
        }
        let mut groups = Vec::with_capacity(desc.groups.len());
        for group in &desc.groups {
            if !group.volume.is_finite() || !group.pitch.is_finite() {
                return Err(MixerError::InvalidValue(format!(
                    "mixer group '{}' has a non-finite volume or pitch",
                    group.name
                )));
            }
            if let Some(cutoff) = group.lowpass_cutoff_hz {
                if !cutoff.is_finite() {
                    return Err(MixerError::InvalidValue(format!(
                        "mixer group '{}' has a non-finite lowpass cutoff",
                        group.name
                    )));
                }
            }
            let parent = match &group.parent {
                Some(parent) => Some(
                    *index
                        .get(parent)
                        .ok_or_else(|| MixerError::UnknownGroup(parent.clone()))?,
                ),
                None => None,
            };
            groups.push(MixGroup {
                name: group.name.clone(),
                parent,
                base_volume: group.volume.max(0.0),
                base_pitch: group.pitch.max(0.0),
                base_lowpass_cutoff_hz: group.lowpass_cutoff_hz.filter(|cutoff| *cutoff > 0.0),
                effective_volume: 0.0,
                effective_pitch: 0.0,
                effective_lowpass_hz: None,
                effects: effects.get(&group.name).cloned().unwrap_or_default(),
            });
        }
        for group in 0..groups.len() {
            let mut cursor = groups[group].parent;
            let mut hops = 0usize;
            while let Some(parent) = cursor {
                hops += 1;
                if hops > groups.len() {
                    return Err(MixerError::InvalidGraph(format!(
                        "mixer group '{}' has a cyclic parent chain",
                        groups[group].name
                    )));
                }
                cursor = groups[parent].parent;
            }
        }
        let mut snapshots = BTreeMap::new();
        for snapshot in desc.snapshots {
            let entries = snapshot
                .entries
                .into_iter()
                .map(|entry| MixSnapshotEntry {
                    group: entry.group,
                    volume: entry.volume,
                    pitch: entry.pitch,
                    lowpass_cutoff_hz: entry.lowpass_cutoff_hz,
                })
                .collect::<Vec<MixSnapshotEntry>>();
            for entry in &entries {
                if !index.contains_key(&entry.group) {
                    return Err(MixerError::UnknownGroup(entry.group.clone()));
                }
            }
            let stored = MixSnapshot {
                name: snapshot.name.clone(),
                transition_seconds: snapshot.transition_seconds,
                entries,
            };
            if snapshots.insert(stored.name.clone(), stored).is_some() {
                return Err(MixerError::InvalidGraph(format!(
                    "duplicate mixer snapshot '{}'",
                    snapshot.name
                )));
            }
        }
        let mut exposed = BTreeMap::new();
        for param in desc.exposed {
            let group = *index
                .get(&param.group)
                .ok_or_else(|| MixerError::UnknownGroup(param.group.clone()))?;
            let stored = ExposedParam {
                group,
                parameter: param.parameter,
            };
            if exposed.insert(param.name.clone(), stored).is_some() {
                return Err(MixerError::InvalidGraph(format!(
                    "duplicate mixer parameter '{}'",
                    param.name
                )));
            }
        }
        let default_group = index.get("Master").copied().unwrap_or(0);
        let mut graph = MixGraph {
            groups,
            index,
            snapshots,
            exposed,
            routes: BTreeMap::new(),
            default_group,
            transition: None,
            sample: 0,
            sample_rate: DEFAULT_MIX_SAMPLE_RATE,
        };
        graph.recompute_effective();
        Ok(graph)
    }

    pub fn group(&self, name: &str) -> Option<&MixGroup> {
        self.index
            .get(name)
            .and_then(|index| self.groups.get(*index))
    }

    pub fn groups(&self) -> &[MixGroup] {
        &self.groups
    }

    pub fn group_effects(&self, group: usize) -> &[MixEffect] {
        self.groups
            .get(group)
            .map(|group| group.effects())
            .unwrap_or(&[])
    }

    pub fn set_group_effects(
        &mut self,
        name: &str,
        chain: MixEffectChain,
    ) -> Result<(), MixerError> {
        let index = *self
            .index
            .get(name)
            .ok_or_else(|| MixerError::UnknownGroup(name.to_string()))?;
        self.groups[index].effects = chain;
        Ok(())
    }

    pub fn group_names(&self) -> Vec<&str> {
        self.groups
            .iter()
            .map(|group| group.name.as_str())
            .collect()
    }

    pub fn group_index(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    pub fn group_name(&self, index: usize) -> Option<&str> {
        self.groups.get(index).map(|group| group.name.as_str())
    }

    pub fn default_group_name(&self) -> &str {
        self.groups
            .get(self.default_group)
            .map(|group| group.name.as_str())
            .unwrap_or("")
    }

    pub fn default_group_index(&self) -> usize {
        self.default_group
    }

    pub fn is_pause_exempt(&self, group: usize) -> bool {
        self.groups
            .get(group)
            .map(|group| group.name == MENU_GROUP_NAME)
            .unwrap_or(false)
    }

    pub fn snapshot_names(&self) -> Vec<&str> {
        self.snapshots.keys().map(String::as_str).collect()
    }

    pub fn exposed_names(&self) -> Vec<&str> {
        self.exposed.keys().map(String::as_str).collect()
    }

    pub fn route(&mut self, entity: u64, group: &str) -> Result<(), MixerError> {
        let index = *self
            .index
            .get(group)
            .ok_or_else(|| MixerError::UnknownGroup(group.to_string()))?;
        self.routes.insert(entity, index);
        Ok(())
    }

    pub fn route_index(&mut self, entity: u64, group: usize) {
        self.routes.insert(entity, group);
    }

    pub fn route_index_of(&self, entity: u64) -> Option<usize> {
        self.routes.get(&entity).copied()
    }

    pub fn route_of(&self, entity: u64) -> Option<&str> {
        self.route_index_of(entity)
            .and_then(|index| self.groups.get(index))
            .map(|group| group.name.as_str())
    }

    pub fn clear_route(&mut self, entity: u64) {
        self.routes.remove(&entity);
    }

    pub fn transition_to_snapshot(&mut self, name: &str, seconds: f32) -> Result<(), MixerError> {
        let snapshot = self
            .snapshots
            .get(name)
            .ok_or_else(|| MixerError::UnknownSnapshot(name.to_string()))?;
        let from = self.current_own_states();
        let mut to = from.clone();
        for entry in &snapshot.entries {
            let group = *self
                .index
                .get(&entry.group)
                .ok_or_else(|| MixerError::UnknownGroup(entry.group.clone()))?;
            if let Some(volume) = entry.volume {
                to[group].volume = volume.max(0.0);
            }
            if let Some(pitch) = entry.pitch {
                to[group].pitch = pitch.max(0.0);
            }
            if let Some(cutoff) = entry.lowpass_cutoff_hz {
                to[group].lowpass_cutoff_hz = Some(cutoff.max(0.0));
            }
        }
        let duration = if seconds.is_finite() && seconds >= 0.0 {
            seconds
        } else {
            snapshot.transition_seconds
        };
        if !duration.is_finite() || duration < 0.0 {
            return Err(MixerError::InvalidValue(format!(
                "snapshot '{name}' has an invalid transition duration"
            )));
        }
        for (group, state) in self.groups.iter_mut().zip(to.iter()) {
            group.base_volume = state.volume;
            group.base_pitch = state.pitch;
            group.base_lowpass_cutoff_hz = state.lowpass_cutoff_hz;
        }
        let duration_samples = (f64::from(duration) * f64::from(self.sample_rate)).round() as u64;
        if duration_samples == 0 {
            self.transition = None;
        } else {
            self.transition = Some(Transition {
                name: name.to_string(),
                start_sample: self.sample,
                duration_samples,
                from,
                to,
            });
        }
        self.recompute_effective();
        Ok(())
    }

    pub fn set_float(&mut self, name: &str, value: f32) -> Result<(), MixerError> {
        let param = *self
            .exposed
            .get(name)
            .ok_or_else(|| MixerError::UnknownParameter(name.to_string()))?;
        if !value.is_finite() {
            return Err(MixerError::InvalidValue(format!(
                "mixer parameter '{name}' needs a finite value"
            )));
        }
        self.apply_parameter(param.group, param.parameter, value);
        Ok(())
    }

    pub fn get_float(&self, name: &str) -> Option<f32> {
        let param = *self.exposed.get(name)?;
        match param.parameter {
            MixParameter::Volume => Some(self.own_state_at(param.group, self.sample).volume),
            MixParameter::Pitch => Some(self.own_state_at(param.group, self.sample).pitch),
            MixParameter::LowpassCutoff => {
                self.effective_state_at(param.group, self.sample)
                    .lowpass_cutoff_hz
            }
        }
    }

    pub fn set_group_parameter(
        &mut self,
        group: &str,
        parameter: MixParameter,
        value: f32,
    ) -> Result<(), MixerError> {
        let index = *self
            .index
            .get(group)
            .ok_or_else(|| MixerError::UnknownGroup(group.to_string()))?;
        if !value.is_finite() {
            return Err(MixerError::InvalidValue(format!(
                "mixer group '{group}' needs a finite value"
            )));
        }
        self.apply_parameter(index, parameter, value);
        Ok(())
    }

    pub fn set_group_volume(&mut self, group: usize, volume: f32) {
        self.apply_parameter(group, MixParameter::Volume, volume);
    }

    pub fn advance_to(&mut self, sample: u64) {
        self.sample = sample;
        let finished = self
            .transition
            .as_ref()
            .map(|transition| sample >= transition.start_sample + transition.duration_samples)
            .unwrap_or(false);
        if finished {
            self.transition = None;
        }
        self.recompute_effective();
    }

    pub fn sample(&self) -> u64 {
        self.sample
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        if sample_rate > 0 {
            self.sample_rate = sample_rate;
        }
    }

    pub fn has_active_transition(&self) -> bool {
        self.transition.is_some()
    }

    pub fn effective_volume_at(&self, group: usize, sample: u64) -> f32 {
        self.effective_state_at(group, sample).volume
    }

    pub fn effective_pitch_at(&self, group: usize, sample: u64) -> f32 {
        self.effective_state_at(group, sample).pitch
    }

    pub fn effective_lowpass_at(&self, group: usize, sample: u64) -> Option<f32> {
        self.effective_state_at(group, sample).lowpass_cutoff_hz
    }

    pub fn effective_state_at(&self, group: usize, sample: u64) -> MixGroupState {
        self.effective_state(group, sample)
    }

    /// The groups whose bus needs the group stage: a low-pass cut or an effect chain.
    pub fn groups_with_group_bus_into(
        &self,
        start_sample: u64,
        end_sample: u64,
        groups: &mut Vec<usize>,
    ) {
        groups.clear();
        groups.extend((0..self.groups.len()).filter(|group| {
            !self.groups[*group].effects().is_empty()
                || self.effective_lowpass_at(*group, start_sample).is_some()
                || self.effective_lowpass_at(*group, end_sample).is_some()
        }));
    }

    fn apply_parameter(&mut self, group: usize, parameter: MixParameter, value: f32) {
        let value = if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        };
        let state = &mut self.groups[group];
        match parameter {
            MixParameter::Volume => state.base_volume = value,
            MixParameter::Pitch => state.base_pitch = value,
            MixParameter::LowpassCutoff => state.base_lowpass_cutoff_hz = Some(value),
        }
        if let Some(transition) = &mut self.transition {
            let mut from = transition.from[group];
            let mut to = transition.to[group];
            match parameter {
                MixParameter::Volume => {
                    from.volume = value;
                    to.volume = value;
                }
                MixParameter::Pitch => {
                    from.pitch = value;
                    to.pitch = value;
                }
                MixParameter::LowpassCutoff => {
                    from.lowpass_cutoff_hz = Some(value);
                    to.lowpass_cutoff_hz = Some(value);
                }
            }
            transition.from[group] = from;
            transition.to[group] = to;
        }
        self.recompute_effective();
    }

    fn reindex(&mut self) {
        self.index.clear();
        for (position, group) in self.groups.iter().enumerate() {
            self.index.insert(group.name.clone(), position);
        }
    }

    fn own_state_at(&self, group: usize, sample: u64) -> MixGroupState {
        let entry = &self.groups[group];
        match &self.transition {
            None => MixGroupState {
                volume: entry.base_volume,
                pitch: entry.base_pitch,
                lowpass_cutoff_hz: entry.base_lowpass_cutoff_hz,
            },
            Some(transition) => {
                let factor = transition.factor_at(sample);
                lerp_state(transition.from[group], transition.to[group], factor)
            }
        }
    }

    fn current_own_states(&self) -> Vec<MixGroupState> {
        match &self.transition {
            None => self.base_own_states(),
            Some(transition) => {
                let factor = transition.factor_at(self.sample);
                (0..self.groups.len())
                    .map(|group| lerp_state(transition.from[group], transition.to[group], factor))
                    .collect()
            }
        }
    }

    fn base_own_states(&self) -> Vec<MixGroupState> {
        self.groups
            .iter()
            .map(|group| MixGroupState {
                volume: group.base_volume,
                pitch: group.base_pitch,
                lowpass_cutoff_hz: group.base_lowpass_cutoff_hz,
            })
            .collect()
    }

    fn recompute_effective(&mut self) {
        let sample = self.sample;
        for group in 0..self.groups.len() {
            let state = self.effective_state(group, sample);
            let entry = &mut self.groups[group];
            entry.effective_volume = state.volume;
            entry.effective_pitch = state.pitch;
            entry.effective_lowpass_hz = state.lowpass_cutoff_hz;
        }
    }

    /// Effective state of one group at a sample: its own state combined with
    /// its parent chain.
    fn effective_state(&self, group: usize, sample: u64) -> MixGroupState {
        let own = self.own_state_at(group, sample);
        let Some(parent) = self.groups.get(group).and_then(|entry| entry.parent) else {
            return own;
        };
        let parent_state = self.effective_state(parent, sample);
        MixGroupState {
            volume: own.volume * parent_state.volume,
            pitch: own.pitch * parent_state.pitch,
            lowpass_cutoff_hz: own.lowpass_cutoff_hz.or(parent_state.lowpass_cutoff_hz),
        }
    }
}

fn lerp_state(from: MixGroupState, to: MixGroupState, factor: f32) -> MixGroupState {
    MixGroupState {
        volume: from.volume + (to.volume - from.volume) * factor,
        pitch: from.pitch + (to.pitch - from.pitch) * factor,
        lowpass_cutoff_hz: lerp_cutoff(from.lowpass_cutoff_hz, to.lowpass_cutoff_hz, factor),
    }
}

fn lerp_cutoff(from: Option<f32>, to: Option<f32>, factor: f32) -> Option<f32> {
    match (from, to) {
        (None, None) => None,
        (Some(from), Some(to)) => Some(from + (to - from) * factor),
        (None, Some(to)) => Some(OPEN_CUTOFF_HZ + (to - OPEN_CUTOFF_HZ) * factor),
        (Some(from), None) => Some(from + (OPEN_CUTOFF_HZ - from) * factor),
    }
}

#[derive(Clone, Debug, Default)]
pub struct GroupFilters {
    filters: BTreeMap<usize, Biquad>,
    chains: BTreeMap<usize, MixEffectChain>,
    states: BTreeMap<usize, GroupEffectState>,
    sample_rate: u32,
}

impl GroupFilters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.filters.clear();
        self.chains.clear();
        self.states.clear();
    }

    /// Rebuilds the state of every group whose chain changed since the last call.
    /// The mix calls it per block, so it must not allocate when nothing changed.
    pub fn set_effects(&mut self, graph: &MixGraph) {
        let rate = graph.sample_rate();
        if self.sample_rate != rate {
            self.sample_rate = rate;
            self.chains.clear();
            self.states.clear();
        }
        for (index, group) in graph.groups().iter().enumerate() {
            let chain = group.effects();
            if self.chains.get(&index).map(|stored| stored.effects()) == Some(chain) {
                continue;
            }
            if chain.is_empty() {
                self.chains.remove(&index);
                self.states.remove(&index);
                continue;
            }
            self.chains
                .insert(index, MixEffectChain::new(chain.to_vec()));
            self.states
                .insert(index, GroupEffectState::new(chain, rate));
        }
    }

    pub fn process(
        &mut self,
        group: usize,
        sample_rate: u32,
        cutoff: Option<f32>,
        left: f32,
        right: f32,
    ) -> (f32, f32) {
        let mut out_left = left;
        let mut out_right = right;
        if let Some(cutoff) = cutoff {
            let rate = sample_rate.max(1);
            let filter = self
                .filters
                .entry(group)
                .or_insert_with(|| Biquad::low_pass(rate, cutoff, GROUP_RESONANCE_Q));
            if (filter.cutoff_hz() - cutoff).abs() > 0.01 {
                filter.configure(rate, cutoff, GROUP_RESONANCE_Q);
            }
            out_left = filter.process(0, out_left);
            out_right = filter.process(1, out_right);
        }
        if let Some(state) = self.states.get_mut(&group) {
            let (effect_left, effect_right) = state.process(out_left, out_right);
            out_left = effect_left;
            out_right = effect_right;
        }
        (out_left, out_right)
    }
}

/// The preallocated DSP state of one chain entry.
#[derive(Clone, Debug)]
enum GroupEffectSlot {
    Distortion(DistortionFilter),
    Chorus(Chorus),
    Reverb(ReverbFilter),
    LowPass(Biquad),
}

/// The chain state of one group, allocated with the group and reused per block.
#[derive(Clone, Debug, Default)]
struct GroupEffectState {
    slots: Vec<GroupEffectSlot>,
}

impl GroupEffectState {
    fn new(chain: &[MixEffect], sample_rate: u32) -> Self {
        let rate = sample_rate.max(1);
        let slots = chain
            .iter()
            .map(|effect| match *effect {
                MixEffect::Distortion { level } => {
                    GroupEffectSlot::Distortion(DistortionFilter::new(level))
                }
                MixEffect::Chorus {
                    delay_ms,
                    depth,
                    rate_hz,
                    feedback,
                    dry_level,
                    wet_level,
                } => GroupEffectSlot::Chorus(Chorus::new(
                    rate,
                    ChorusParams {
                        delay_ms,
                        depth,
                        rate_hz,
                        feedback,
                        dry_level,
                        wet_level,
                    },
                )),
                MixEffect::Reverb {
                    room_size,
                    damping,
                    wet_level,
                    dry_level,
                } => GroupEffectSlot::Reverb(ReverbFilter::new(
                    rate, room_size, damping, wet_level, dry_level,
                )),
                MixEffect::LowPass {
                    cutoff_hz,
                    resonance_q,
                } => GroupEffectSlot::LowPass(Biquad::low_pass(rate, cutoff_hz, resonance_q)),
            })
            .collect();
        Self { slots }
    }

    fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut out_left = left;
        let mut out_right = right;
        for slot in &mut self.slots {
            match slot {
                GroupEffectSlot::Distortion(filter) => {
                    let (distorted_left, distorted_right) = filter.process(out_left, out_right);
                    out_left = distorted_left;
                    out_right = distorted_right;
                }
                GroupEffectSlot::Chorus(chorus) => {
                    let (chorus_left, chorus_right) = chorus.process(out_left, out_right);
                    out_left = chorus_left;
                    out_right = chorus_right;
                }
                GroupEffectSlot::Reverb(reverb) => {
                    let (reverb_left, reverb_right) = reverb.process(out_left, out_right);
                    out_left = reverb_left;
                    out_right = reverb_right;
                }
                GroupEffectSlot::LowPass(filter) => {
                    out_left = filter.process(0, out_left);
                    out_right = filter.process(1, out_right);
                }
            }
        }
        (out_left, out_right)
    }
}

/// Mixer-facing operations of the audio world. They live beside the mix graph
/// they drive so the graph and its only owner stay in one place.
impl AudioWorld {
    pub fn set_group_volume(&mut self, group: AudioMixerGroup, volume: f32) {
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let Some(index) = self.mixer.group_index(group.name()) {
            self.mixer.set_group_volume(index, volume);
        }
    }

    pub fn group_volume(&self, group: AudioMixerGroup) -> f32 {
        self.mixer
            .group(group.name())
            .map(|group| group.volume())
            .unwrap_or(1.0)
    }

    pub fn set_source_group(&mut self, entity: EntityId, group: AudioMixerGroup) {
        let source = self.ensure_source(entity);
        source.group = group;
        if let Some(index) = self.mixer.group_index(group.name()) {
            self.mixer.route_index(entity.as_u64(), index);
        }
    }

    pub fn source_group(&self, entity: EntityId) -> AudioMixerGroup {
        self.sources
            .get(&entity)
            .map(|s| s.group)
            .unwrap_or_default()
    }

    pub fn mixer(&self) -> &MixGraph {
        &self.mixer
    }

    pub fn mixer_mut(&mut self) -> &mut MixGraph {
        &mut self.mixer
    }

    pub fn set_mixer(&mut self, mixer: MixGraph) {
        self.mixer = mixer;
        self.mixer.set_sample_rate(self.effective_sample_rate());
        self.group_filters.clear();
        self.group_filters.set_effects(&self.mixer);
    }

    pub fn route_source(&mut self, entity: EntityId, group: &str) -> Result<(), MixerError> {
        self.mixer.route(entity.as_u64(), group)
    }

    pub fn transition_to_snapshot(&mut self, name: &str, seconds: f32) -> Result<(), MixerError> {
        self.mixer.transition_to_snapshot(name, seconds)
    }

    pub fn set_float(&mut self, name: &str, value: f32) -> Result<(), MixerError> {
        self.mixer.set_float(name, value)
    }

    pub fn get_float(&self, name: &str) -> Option<f32> {
        self.mixer.get_float(name)
    }
}

#[cfg(test)]
mod tests {
    use unitas_core::EntityId;

    use crate::{AudioClip, AudioWorld};

    use super::{
        MixEffect, MixEffectChain, MixExposedParamDesc, MixGraph, MixGraphDesc, MixGroupDesc,
        MixParameter, MixSnapshotDesc, MixSnapshotEntryDesc, MixerError,
    };

    const SAMPLE_RATE: u32 = 44100;

    fn mixer_graph() -> Result<MixGraph, MixerError> {
        MixGraph::from_desc(MixGraphDesc {
            groups: vec![
                MixGroupDesc {
                    name: "Master".to_string(),
                    parent: None,
                    volume: 1.0,
                    pitch: 1.0,
                    lowpass_cutoff_hz: None,
                },
                MixGroupDesc {
                    name: "Music".to_string(),
                    parent: Some("Master".to_string()),
                    volume: 1.0,
                    pitch: 1.0,
                    lowpass_cutoff_hz: None,
                },
                MixGroupDesc {
                    name: "Sfx".to_string(),
                    parent: Some("Master".to_string()),
                    volume: 1.0,
                    pitch: 1.0,
                    lowpass_cutoff_hz: None,
                },
            ],
            snapshots: vec![MixSnapshotDesc {
                name: "Paused".to_string(),
                transition_seconds: 0.3,
                entries: vec![MixSnapshotEntryDesc {
                    group: "Music".to_string(),
                    volume: Some(0.2),
                    pitch: None,
                    lowpass_cutoff_hz: Some(800.0),
                }],
            }],
            exposed: vec![MixExposedParamDesc {
                name: "MusicVolume".to_string(),
                group: "Music".to_string(),
                parameter: MixParameter::Volume,
            }],
        })
    }

    fn tone_world() -> Result<(AudioWorld, EntityId), MixerError> {
        let mut world = AudioWorld::new();
        world.set_mixer(mixer_graph()?);
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            samples: vec![0.5; SAMPLE_RATE as usize],
            duration: 1.0,
        });
        let entity = EntityId::new(7);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, false);
        Ok((world, entity))
    }

    fn music_group(world: &AudioWorld) -> Result<&crate::mixer::MixGroup, MixerError> {
        world
            .mixer()
            .group("Music")
            .ok_or_else(|| MixerError::UnknownGroup("Music".to_string()))
    }

    #[test]
    fn a_group_effect_chain_rides_the_group_bus() -> Result<(), MixerError> {
        let mut graph = mixer_graph()?;
        graph.set_group_effects(
            "Music",
            MixEffectChain::new(vec![MixEffect::Distortion { level: 0.9 }]),
        )?;
        let music = graph
            .group("Music")
            .ok_or_else(|| MixerError::UnknownGroup("Music".to_string()))?;
        assert_eq!(music.effects().len(), 1);
        assert_eq!(music.effects()[0].kind(), super::MixEffectKind::Distortion);

        let mut world = AudioWorld::new();
        world.set_mixer(graph);
        let clip_id = world.register_clip(AudioClip {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            samples: vec![0.5; SAMPLE_RATE as usize],
            duration: 1.0,
        });
        let entity = EntityId::new(9);
        world.ensure_source(entity);
        world.set_source_clip(entity, Some(clip_id));
        world.play(entity, false);
        world.route_source(entity, "Music")?;
        let output = world.mix(512);
        assert!(
            output.iter().any(|sample| *sample > 0.6),
            "the group effect chain left the bus untouched"
        );
        Ok(())
    }

    #[test]
    fn the_default_graph_keeps_the_master_sfx_music_and_menu_groups() {
        let graph = MixGraph::default_graph();
        for name in ["Master", "Sfx", "Music", "Menu"] {
            assert!(graph.group(name).is_some(), "missing group {name}");
        }
        let music = graph.group("Music");
        assert_eq!(music.map(|group| group.effective_volume()), Some(1.0));
        assert_eq!(music.map(|group| group.effective_pitch()), Some(1.0));
    }

    #[test]
    fn a_snapshot_transition_reaches_the_music_group_target_within_one_frame(
    ) -> Result<(), MixerError> {
        let (mut world, entity) = tone_world()?;
        world.route_source(entity, "Music")?;
        world.transition_to_snapshot("Paused", 0.3)?;
        let deadline = 13230u64;
        world.mix((deadline - 1) as usize);
        let before = music_group(&world)?;
        assert!(
            before.effective_volume() > 0.2,
            "the transition must still be in flight: {}",
            before.effective_volume()
        );
        assert!(
            before.effective_volume() < 0.21,
            "the transition must still be in flight: {}",
            before.effective_volume()
        );
        world.mix(1);
        let after = music_group(&world)?;
        assert!(
            (after.effective_volume() - 0.2).abs() < 1e-6,
            "volume {}",
            after.effective_volume()
        );
        assert!(
            (after.effective_lowpass_hz().unwrap_or(0.0) - 800.0).abs() < 1e-3,
            "lowpass {:?}",
            after.effective_lowpass_hz()
        );
        Ok(())
    }

    #[test]
    fn an_exposed_parameter_round_trips_and_changes_the_rendered_level() -> Result<(), MixerError> {
        let (mut world, entity) = tone_world()?;
        world.route_source(entity, "Music")?;
        let before = world.mix(64);
        world.set_float("MusicVolume", 0.5)?;
        assert_eq!(world.get_float("MusicVolume"), Some(0.5));
        let after = world.mix(64);
        for frame in 0..64 {
            assert!(
                (after[frame * 2] - before[frame * 2] * 0.5).abs() < 1e-6,
                "frame {frame}: {} vs {}",
                after[frame * 2],
                before[frame * 2]
            );
        }
        Ok(())
    }

    #[test]
    fn zeroing_one_group_silences_only_that_groups_sources() -> Result<(), MixerError> {
        let (mut world, music) = tone_world()?;
        let clip = world.source(music).and_then(|source| source.clip);
        let sfx = EntityId::new(8);
        world.ensure_source(sfx);
        world.set_source_clip(sfx, clip);
        world.play(sfx, false);
        world.route_source(music, "Music")?;
        world.route_source(sfx, "Sfx")?;
        world.set_float("MusicVolume", 0.0)?;
        let mixed = world.mix(32);
        for frame in 0..32 {
            assert!(
                (mixed[frame * 2] - 0.5).abs() < 1e-6,
                "frame {frame}: {}",
                mixed[frame * 2]
            );
        }
        Ok(())
    }
}
