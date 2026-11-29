"""Gate: C# P/Invoke declarations must match Rust export widths.

Regression check for the wasm32 boot trap: C# ``IntPtr`` against Rust
``u64`` is invisible on 64-bit hosts and traps on wasm32 with a
``call_indirect`` signature mismatch. See ``tools/runtime_abi_widths.py``.
"""

from __future__ import annotations

from pathlib import Path

from tools.runtime_abi_widths import collect_mismatches

REPO_ROOT = Path(__file__).resolve().parent.parent
CSHARP_GLOB = "bridge/Unitas.Bridge/RuntimeInterop*.cs"
RUST_DIR = REPO_ROOT / "crates/unitas-runtime/src"


def test_checker_detects_pointer_width_mismatch(tmp_path: Path) -> None:
    csharp = tmp_path / "RuntimeInterop.cs"
    csharp.write_text(
        """
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_load_scene(
            ulong runtime, IntPtr address, ulong length);
        """,
        encoding="utf-8",
    )
    rust = tmp_path / "abi.rs"
    rust.write_text(
        """
        pub extern "C" fn unitas_runtime_path_buffer(runtime: u64, capacity: u64) -> u64 {
            0
        }
        pub extern "C" fn unitas_runtime_load_scene(
            runtime: u64, address: usize, length: u64) -> i32;
        """,
        encoding="utf-8",
    )
    mismatches = collect_mismatches([csharp], [rust])
    assert mismatches == ["unitas_runtime_path_buffer return: C# width PTR vs Rust width 8"]


def test_checker_accepts_aligned_signatures(tmp_path: Path) -> None:
    csharp = tmp_path / "RuntimeInterop.cs"
    csharp.write_text(
        """
        [DllImport(LibraryName, EntryPoint = "unitas_runtime_new")]
        public static extern ulong unitas_runtime_new_native();
        [DllImport(LibraryName)]
        public static extern int unitas_runtime_body_position(
            ulong runtime,
            ulong entity,
            IntPtr outBuffer);
        """,
        encoding="utf-8",
    )
    rust = tmp_path / "abi.rs"
    rust.write_text(
        """
        pub extern "C" fn unitas_runtime_new() -> u64;
        pub extern "C" fn unitas_runtime_body_position(
            runtime: u64,
            entity: u64,
            out_buffer: *mut f32,
        ) -> i32 {
            0
        }
        """,
        encoding="utf-8",
    )
    assert collect_mismatches([csharp], [rust]) == []


def test_runtime_bridge_and_exports_agree_on_abi_widths() -> None:
    csharp_paths = sorted(REPO_ROOT.glob(CSHARP_GLOB))
    rust_paths = sorted(RUST_DIR.glob("*.rs"))
    assert csharp_paths, "no C# interop sources found"
    assert rust_paths, "no Rust runtime sources found"
    mismatches = collect_mismatches(csharp_paths, rust_paths)
    assert mismatches == [], "ABI width mismatches:\n" + "\n".join(mismatches)
