using System;

namespace UnityEngine
{
    public readonly struct AnimatorScriptMessage
    {
        public AnimatorScriptMessage(Animator? animator, AnimatorStateInfo stateInfo, int layerIndex, string? machineName = null)
        {
            Animator = animator;
            StateInfo = stateInfo;
            LayerIndex = layerIndex;
            MachineName = machineName ?? string.Empty;
        }

        public Animator? Animator { get; }

        public AnimatorStateInfo StateInfo { get; }

        public int LayerIndex { get; }

        public string MachineName { get; }
    }
}
