namespace UnityEngine
{
    // Typed animator-message dispatch surface implemented by generated script glue
    // handlers, mirroring IUnitasMessageHandler. Animator signatures carry more than
    // one argument, which the generic zero/one-argument dispatch cannot express, and
    // source-level reflection is banned by the repository gates.
    public interface IUnitasAnimatorMessageHandler
    {
        bool DispatchAnimatorState(string message, Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

        bool DispatchAnimatorMachine(string message, string stateMachineName, int layerIndex);

        bool DispatchAnimatorIK(string message, int layerIndex);

        bool DispatchAnimatorMove(string message);
    }
}
