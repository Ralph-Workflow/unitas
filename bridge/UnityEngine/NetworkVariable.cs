using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unity.Netcode
{
    public abstract class NetworkVariableBase
    {
        public uint VariableId { get; set; }

        public NetworkObject? Owner { get; set; }

        public abstract void ApplyValue(byte[] value);
    }

    public class NetworkVariable<T> : NetworkVariableBase
    {
        private readonly T _initialValue;
        private T _value;

        public delegate void OnValueChangedDelegate(T previousValue, T newValue);

        public OnValueChangedDelegate? OnValueChanged;

        public NetworkVariable(T value = default!)
        {
            _initialValue = value;
            _value = value;
        }

        public NetworkVariable(
            T value,
            NetworkVariableReadPermission readPermission,
            NetworkVariableWritePermission writePermission)
            : this(value)
        {
            ReadPermission = readPermission;
            WritePermission = writePermission;
        }

        public NetworkVariableReadPermission ReadPermission { get; set; } = NetworkVariableReadPermission.Everyone;

        public NetworkVariableWritePermission WritePermission { get; set; } = NetworkVariableWritePermission.Server;

        public T Value
        {
            get => _value;
            set
            {
                if (!CanWrite())
                {
                    throw new InvalidOperationException(
                        "Network variable " + VariableId.ToString(System.Globalization.CultureInfo.InvariantCulture)
                        + " does not allow a write by this participant.");
                }

                T previous = _value;
                if (EqualityComparer<T>.Default.Equals(previous, value))
                {
                    return;
                }

                _value = value;
                byte[] encoded = NetworkVariableCodec.Encode(value);
                NetworkObject? owner = Owner;
                if (owner != null && owner.Manager != null)
                {
                    owner.Manager.SetVariable(owner.NetworkObjectId, VariableId, encoded);
                }

                OnValueChanged?.Invoke(previous, value);
            }
        }

        public bool CanWrite()
        {
            NetworkObject? owner = Owner;
            if (owner == null || owner.Manager == null)
            {
                return true;
            }

            if (WritePermission == NetworkVariableWritePermission.Server)
            {
                return owner.Manager.IsServer;
            }

            return owner.IsOwner;
        }

        public bool CanRead()
        {
            NetworkObject? owner = Owner;
            if (owner == null || owner.Manager == null)
            {
                return true;
            }

            if (ReadPermission == NetworkVariableReadPermission.Everyone)
            {
                return true;
            }

            return owner.IsOwner;
        }

        public override void ApplyValue(byte[] value)
        {
            T decoded = NetworkVariableCodec.Decode<T>(value);
            T previous = _value;
            if (EqualityComparer<T>.Default.Equals(previous, decoded))
            {
                return;
            }

            _value = decoded;
            OnValueChanged?.Invoke(previous, decoded);
        }
    }

    public static class NetworkVariableCodec
    {
        public static byte[] Encode<T>(T value)
        {
            switch (value)
            {
                case bool boolean:
                    return new[] { boolean ? (byte)1 : (byte)0 };
                case byte number:
                    return new[] { number };
                case int number:
                    return BitConverter.GetBytes(number);
                case uint number:
                    return BitConverter.GetBytes(number);
                case long number:
                    return BitConverter.GetBytes(number);
                case ulong number:
                    return BitConverter.GetBytes(number);
                case float number:
                    return BitConverter.GetBytes(number);
                case double number:
                    return BitConverter.GetBytes(number);
                case string text:
                    return System.Text.Encoding.UTF8.GetBytes(text);
                case Vector3 vector:
                    return EncodeFloats(vector.x, vector.y, vector.z);
                case Quaternion quaternion:
                    return EncodeFloats(quaternion.x, quaternion.y, quaternion.z, quaternion.w);
                default:
                    throw new NotSupportedException(
                        "Network variables do not carry the type " + typeof(T).Name + ".");
            }
        }

        public static T Decode<T>(byte[] value)
        {
            object? decoded;
            if (typeof(T) == typeof(bool))
            {
                decoded = value.Length > 0 && value[0] != 0;
            }
            else if (typeof(T) == typeof(byte))
            {
                decoded = value.Length > 0 ? value[0] : (byte)0;
            }
            else if (typeof(T) == typeof(int))
            {
                decoded = BitConverter.ToInt32(value, 0);
            }
            else if (typeof(T) == typeof(uint))
            {
                decoded = BitConverter.ToUInt32(value, 0);
            }
            else if (typeof(T) == typeof(long))
            {
                decoded = BitConverter.ToInt64(value, 0);
            }
            else if (typeof(T) == typeof(ulong))
            {
                decoded = BitConverter.ToUInt64(value, 0);
            }
            else if (typeof(T) == typeof(float))
            {
                decoded = BitConverter.ToSingle(value, 0);
            }
            else if (typeof(T) == typeof(double))
            {
                decoded = BitConverter.ToDouble(value, 0);
            }
            else if (typeof(T) == typeof(string))
            {
                decoded = System.Text.Encoding.UTF8.GetString(value);
            }
            else if (typeof(T) == typeof(Vector3))
            {
                decoded = new Vector3(ReadSingle(value, 0), ReadSingle(value, 4), ReadSingle(value, 8));
            }
            else if (typeof(T) == typeof(Quaternion))
            {
                decoded = new Quaternion(
                    ReadSingle(value, 0),
                    ReadSingle(value, 4),
                    ReadSingle(value, 8),
                    ReadSingle(value, 12));
            }
            else
            {
                throw new NotSupportedException(
                    "Network variables do not carry the type " + typeof(T).Name + ".");
            }

            return (T)decoded;
        }

        private static byte[] EncodeFloats(params float[] values)
        {
            byte[] bytes = new byte[values.Length * 4];
            for (int index = 0; index < values.Length; index++)
            {
                Array.Copy(BitConverter.GetBytes(values[index]), 0, bytes, index * 4, 4);
            }

            return bytes;
        }

        private static float ReadSingle(byte[] value, int offset)
        {
            if (offset + 4 > value.Length)
            {
                return 0f;
            }

            return BitConverter.ToSingle(value, offset);
        }
    }
}
