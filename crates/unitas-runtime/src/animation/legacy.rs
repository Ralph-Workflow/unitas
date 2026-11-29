use unitas_animation::{
    AnimationClip, AnimationEvent, SampledBinding, WrapMode, blend_sampled_bindings,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyCullingType {
    AlwaysAnimate,
    CullUpdateTransforms,
    CullCompletely,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegacyClipEntry {
    pub name: String,
    pub clip: AnimationClip,
    pub legacy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyAnimationState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegacyAnimationSample {
    pub bindings: Vec<SampledBinding>,
    pub fired_events: Vec<AnimationEvent>,
    pub errors: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LegacyCrossFade {
    from: usize,
    elapsed: f32,
    duration: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegacyAnimationComponent {
    clips: Vec<LegacyClipEntry>,
    playing: Option<usize>,
    queue: Vec<usize>,
    cross_fade: Option<LegacyCrossFade>,
    blended: Vec<(usize, f32)>,
    time: f32,
    weight: f32,
    layer: usize,
    culling: LegacyCullingType,
    visible: bool,
    errors: Vec<String>,
}

impl Default for LegacyAnimationComponent {
    fn default() -> Self {
        Self::new()
    }
}

impl LegacyAnimationComponent {
    pub fn new() -> Self {
        Self {
            clips: Vec::new(),
            playing: None,
            queue: Vec::new(),
            cross_fade: None,
            blended: Vec::new(),
            time: 0.0,
            weight: 1.0,
            layer: 0,
            culling: LegacyCullingType::AlwaysAnimate,
            visible: true,
            errors: Vec::new(),
        }
    }

    pub fn add_clip(&mut self, name: impl Into<String>, clip: AnimationClip, legacy: bool) {
        let name = name.into();
        self.clips.retain(|entry| entry.name != name);
        self.clips.push(LegacyClipEntry { name, clip, legacy });
    }

    pub fn clip_names(&self) -> Vec<String> {
        self.clips.iter().map(|entry| entry.name.clone()).collect()
    }

    pub fn weight(&self) -> f32 {
        self.weight
    }

    pub fn set_weight(&mut self, weight: f32) {
        if weight.is_finite() {
            self.weight = weight.clamp(0.0, 1.0);
        }
    }

    pub fn layer(&self) -> usize {
        self.layer
    }

    pub fn set_layer(&mut self, layer: usize) {
        self.layer = layer;
    }

    pub fn culling_type(&self) -> LegacyCullingType {
        self.culling
    }

    pub fn set_culling_type(&mut self, culling: LegacyCullingType) {
        self.culling = culling;
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    pub fn state(&self, name: &str) -> LegacyAnimationState {
        let Some(index) = self.clips.iter().position(|entry| entry.name == name) else {
            return LegacyAnimationState::Stopped;
        };
        if self.playing == Some(index) {
            LegacyAnimationState::Playing
        } else {
            LegacyAnimationState::Stopped
        }
    }

    pub fn is_playing(&self, name: &str) -> bool {
        self.state(name) == LegacyAnimationState::Playing
    }

    pub fn play(&mut self, name: &str) -> Result<(), String> {
        let index = match self.resolve(name) {
            Ok(index) => index,
            Err(message) => return self.fail(message),
        };
        self.playing = Some(index);
        self.time = 0.0;
        self.cross_fade = None;
        self.blended.clear();
        Ok(())
    }

    pub fn cross_fade(&mut self, name: &str, fade_length: f32) -> Result<(), String> {
        let index = match self.resolve(name) {
            Ok(index) => index,
            Err(message) => return self.fail(message),
        };
        let duration = if fade_length.is_finite() {
            fade_length.max(0.0)
        } else {
            0.0
        };
        if duration <= 0.0 {
            self.playing = Some(index);
            self.time = 0.0;
            self.cross_fade = None;
            return Ok(());
        }
        if let Some(previous) = self.playing {
            self.cross_fade = Some(LegacyCrossFade {
                from: previous,
                elapsed: 0.0,
                duration,
            });
        }
        self.playing = Some(index);
        self.time = 0.0;
        self.blended.clear();
        Ok(())
    }

    pub fn blend(&mut self, name: &str, weight: f32) -> Result<(), String> {
        let index = match self.resolve(name) {
            Ok(index) => index,
            Err(message) => return self.fail(message),
        };
        let weight = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.blended.retain(|(existing, _)| *existing != index);
        if weight > 0.0 {
            self.blended.push((index, weight));
        }
        Ok(())
    }

    pub fn play_queued(&mut self, name: &str) -> Result<(), String> {
        let index = match self.resolve(name) {
            Ok(index) => index,
            Err(message) => return self.fail(message),
        };
        self.queue.push(index);
        Ok(())
    }

    pub fn step(&mut self, delta_seconds: f32) -> LegacyAnimationSample {
        let delta = if delta_seconds.is_finite() && delta_seconds > 0.0 {
            delta_seconds
        } else {
            0.0
        };
        if self.culling == LegacyCullingType::CullCompletely && !self.visible {
            return LegacyAnimationSample {
                bindings: Vec::new(),
                fired_events: Vec::new(),
                errors: Vec::new(),
            };
        }
        let Some(index) = self.playing else {
            return LegacyAnimationSample {
                bindings: Vec::new(),
                fired_events: Vec::new(),
                errors: Vec::new(),
            };
        };
        let previous_time = self.time;
        self.time += delta;
        let sample = self.clips[index].clip.sample(previous_time, self.time);
        let mut bindings = sample.bindings;
        let mut fired_events = sample.fired_events;
        if let Some(mut fade) = self.cross_fade {
            fade.elapsed += delta;
            let alpha = if fade.duration > 0.0 {
                (fade.elapsed / fade.duration).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let from_sample = self.clips[fade.from].clip.sample(previous_time, self.time);
            bindings = blend_sampled_bindings(&from_sample.bindings, &bindings, alpha);
            fired_events.extend(from_sample.fired_events);
            if alpha >= 1.0 {
                self.cross_fade = None;
            } else {
                self.cross_fade = Some(fade);
            }
        }
        for (blend_index, weight) in self.blended.clone() {
            let blend_sample = self.clips[blend_index]
                .clip
                .sample(previous_time, self.time);
            bindings = blend_sampled_bindings(&bindings, &blend_sample.bindings, weight);
            fired_events.extend(blend_sample.fired_events);
        }
        let duration = self.clips[index].clip.effective_duration();
        let finished = duration > 0.0
            && self.time >= duration
            && matches!(
                self.clips[index].clip.wrap_mode,
                WrapMode::Once | WrapMode::ClampForever
            );
        if finished {
            if let Some(next) = self.queue.first().copied() {
                self.queue.remove(0);
                self.playing = Some(next);
                self.time = 0.0;
            } else {
                self.playing = None;
                self.time = duration;
            }
        }
        LegacyAnimationSample {
            bindings,
            fired_events,
            errors: Vec::new(),
        }
    }

    fn resolve(&self, name: &str) -> Result<usize, String> {
        let Some(index) = self.clips.iter().position(|entry| entry.name == name) else {
            return Err(format!(
                "animation clip '{name}' is not assigned to the legacy animation component"
            ));
        };
        if !self.clips[index].legacy {
            return Err(format!(
                "animation clip '{name}' is not marked legacy and does not play"
            ));
        }
        Ok(index)
    }

    fn fail(&mut self, message: String) -> Result<(), String> {
        if !self.errors.contains(&message) {
            self.errors.push(message.clone());
        }
        Err(message)
    }
}
