using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;

namespace UnityEngine
{
    public interface IUnitasAnimatorMessages
    {
        bool OnStateEnter(Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

        bool OnStateUpdate(Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

        bool OnStateExit(Animator animator, AnimatorStateInfo stateInfo, int layerIndex);

        bool OnStateMachineEnter(string machineName, int layerIndex);

        bool OnStateMachineExit(string machineName, int layerIndex);

        bool OnAnimatorIK(int layerIndex);

        bool OnAnimatorMove();
    }

    public static class AnimatorMessages
    {
        private static readonly List<(Type ScriptType, Func<MonoBehaviour, IUnitasAnimatorMessages?> Factory)> Factories =
            new List<(Type, Func<MonoBehaviour, IUnitasAnimatorMessages?>)>();

        private static readonly ConditionalWeakTable<MonoBehaviour, IUnitasAnimatorMessages> Instances =
            new ConditionalWeakTable<MonoBehaviour, IUnitasAnimatorMessages>();

        public static void RegisterHandlerFactory<TScript>(Func<TScript, IUnitasAnimatorMessages?> factory)
            where TScript : MonoBehaviour
        {
            if (factory is null)
            {
                throw new ArgumentNullException(nameof(factory));
            }

            Factories.Add((typeof(TScript), script => script is TScript typed ? factory(typed) : null));
        }

        public static bool TryGetHandler(MonoBehaviour? script, out IUnitasAnimatorMessages? handler)
        {
            handler = null;
            if (script is null || script.IsDestroyed)
            {
                return false;
            }

            if (Instances.TryGetValue(script, out IUnitasAnimatorMessages? cached))
            {
                handler = cached;
                return true;
            }

            for (int index = Factories.Count - 1; index >= 0; index--)
            {
                IUnitasAnimatorMessages? candidate = Factories[index].Factory(script);
                if (candidate != null)
                {
                    Instances.AddOrUpdate(script, candidate);
                    handler = candidate;
                    return true;
                }
            }

            return false;
        }

        internal static void Clear()
        {
            Factories.Clear();
            Instances.Clear();
        }
    }

    internal readonly struct AnimatorScriptMethodSet
    {
        public static readonly AnimatorScriptMethodSet Missing;

        private readonly IUnitasAnimatorMessages? _handler;

        public AnimatorScriptMethodSet(IUnitasAnimatorMessages handler)
        {
            _handler = handler;
        }

        public bool OnStateEnter(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
        {
            return _handler?.OnStateEnter(animator, stateInfo, layerIndex) ?? false;
        }

        public bool OnStateUpdate(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
        {
            return _handler?.OnStateUpdate(animator, stateInfo, layerIndex) ?? false;
        }

        public bool OnStateExit(Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
        {
            return _handler?.OnStateExit(animator, stateInfo, layerIndex) ?? false;
        }

        public bool OnStateMachineEnter(string machineName, int layerIndex)
        {
            return _handler?.OnStateMachineEnter(machineName, layerIndex) ?? false;
        }

        public bool OnStateMachineExit(string machineName, int layerIndex)
        {
            return _handler?.OnStateMachineExit(machineName, layerIndex) ?? false;
        }

        public bool OnAnimatorIK(int layerIndex)
        {
            return _handler?.OnAnimatorIK(layerIndex) ?? false;
        }

        public bool OnAnimatorMove()
        {
            return _handler?.OnAnimatorMove() ?? false;
        }
    }
}
