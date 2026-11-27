#

## Guidelines

- Log through the `log` crate macros (`log::info!("Audio level: {}", self.audio_level);`) with
  `obs_rs::log::Logger` installed in `Module::load`, so records reach the OBS log. Never `println!`.

## Reference

A C/C++ project is used as the reference implementation; it lives in a `references/` directory.
It is not part of the git repository and is fetched separately.

### Technology overview

- The avatar is driven by the Live2D Cubism SDK.

#### Live2D Cubism SDK

Every frame, the parameters in `Model.cpp` are updated in `model::Update`:

1. Motion (Animation):
    SDK Class: `CubismMotionManager`
    Functionality: Plays predefined .motion3.json files.
    Usage: `_motionManager->UpdateMotion(_model, deltaTimeSeconds)` applies the base animation to the model's parameters.

2. Physics (Secondary Motion):
    SDK Class: CubismPhysics
    Functionality: Calculates physics for hair, clothes, etc., based on the current model state.
    Usage: `_physics->Evaluate(_model, deltaTimeSeconds)` adds physics effects on top of the animation.

3. Pose (Part Switching):
    SDK Class: CubismPose
    Functionality: Manages part opacity to switch parts (e.g., changing arms).
    Usage: `_pose->UpdateParameters(_model, deltaTimeSeconds)`.

4. Procedural Animation:
    Eye Blink: CubismEyeBlink automatically handles blinking parameters.
    Breath: CubismBreath applies a sine wave to specific parameters (like ParamBreath, ParamAngleX) to simulate breathing.

5. Manual Input (Mouse/Tracking):
    Mechanism: Directly modifying parameter values using `_model->AddParameterValue(id, value)`.
    Reference Logic:
    Head Tracking: Maps mouse position to `ParamAngleX`, `ParamAngleY`, `ParamAngleZ`, `ParamBodyAngleX`, `ParamEyeBallX`, `ParamEyeBallY`.
    Mouse Interaction: Maps mouse position to custom parameters `ParamMouseX`, `ParamMouseY`.
    Clicks: Maps mouse clicks to `ParamMouseLeftDown`, `ParamMouseRightDown`.
