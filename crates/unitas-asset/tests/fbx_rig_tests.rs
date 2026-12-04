use unitas_asset::model::fbx::{import_fbx, import_fbx_skinned};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FBX_VERSION_64: u32 = 7500;

struct NodeSpec<'a> {
    name: &'a str,
    properties: Vec<Vec<u8>>,
    children: Vec<NodeSpec<'a>>,
}

fn node<'a>(name: &'a str, properties: Vec<Vec<u8>>, children: Vec<NodeSpec<'a>>) -> NodeSpec<'a> {
    NodeSpec {
        name,
        properties,
        children,
    }
}

fn prop_string(value: &str) -> Vec<u8> {
    let mut out = vec![b'S'];
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
    out
}

fn prop_int(value: i32) -> Vec<u8> {
    let mut out = vec![b'I'];
    out.extend_from_slice(&value.to_le_bytes());
    out
}

fn prop_int64(value: i64) -> Vec<u8> {
    let mut out = vec![b'L'];
    out.extend_from_slice(&value.to_le_bytes());
    out
}

fn prop_double_array(values: &[f64]) -> Vec<u8> {
    let mut out = vec![b'd'];
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&((values.len() * 8) as u32).to_le_bytes());
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn prop_int_array(values: &[i32]) -> Vec<u8> {
    let mut out = vec![b'i'];
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&((values.len() * 4) as u32).to_le_bytes());
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn build_node(base: u64, spec: &NodeSpec, is_64: bool) -> Vec<u8> {
    let property_bytes: Vec<u8> = spec.properties.concat();
    let name_len = spec.name.len();
    let header_len = if is_64 {
        8 + 4 + 8 + 1 + name_len
    } else {
        4 + 4 + 4 + 1 + name_len
    };
    let children_base = base + header_len as u64 + property_bytes.len() as u64;
    let mut child_bytes: Vec<Vec<u8>> = Vec::new();
    let mut offset = children_base;
    for child in &spec.children {
        let bytes = build_node(offset, child, is_64);
        offset += bytes.len() as u64;
        child_bytes.push(bytes);
    }
    let content_len: usize =
        property_bytes.len() + child_bytes.iter().map(|bytes| bytes.len()).sum::<usize>();
    let end_offset = base + header_len as u64 + content_len as u64;

    let mut out = Vec::new();
    if is_64 {
        out.extend_from_slice(&end_offset.to_le_bytes());
        out.extend_from_slice(&(spec.properties.len() as u32).to_le_bytes());
        out.extend_from_slice(&(property_bytes.len() as u64).to_le_bytes());
    } else {
        out.extend_from_slice(&(end_offset as u32).to_le_bytes());
        out.extend_from_slice(&(spec.properties.len() as u32).to_le_bytes());
        out.extend_from_slice(&(property_bytes.len() as u32).to_le_bytes());
    }
    out.push(name_len as u8);
    out.extend_from_slice(spec.name.as_bytes());
    out.extend_from_slice(&property_bytes);
    for bytes in child_bytes {
        out.extend_from_slice(&bytes);
    }
    out
}

/// The FBX file of two top level nodes, the objects and the connections.
fn fbx_file_with_roots(roots: &[&NodeSpec], version: u32) -> Vec<u8> {
    let is_64 = version >= FBX_VERSION_64;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"Kaydara FBX Binary  \x00");
    bytes.extend_from_slice(&version.to_le_bytes());
    if is_64 {
        bytes.extend_from_slice(&[0u8; 16]);
    } else {
        bytes.extend_from_slice(&[0u8; 2]);
    }
    for root in roots {
        let root_bytes = build_node(bytes.len() as u64, root, is_64);
        bytes.extend_from_slice(&root_bytes);
    }
    bytes
}

fn identity_matrix() -> Vec<f64> {
    vec![
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// A cluster of a skin deformer: the vertices it drives and the bind matrix
/// of its bone.
fn cluster_node<'a>(id: i64, name: &str, indices: &[i32], weights: &[f64]) -> NodeSpec<'a> {
    node(
        "Deformer",
        vec![
            prop_int64(id),
            prop_string(&format!("{name}\u{0}\u{1}SubDeformer")),
            prop_string("Cluster"),
        ],
        vec![
            node("Version", vec![prop_int(100)], vec![]),
            node("Indexes", vec![prop_int_array(indices)], vec![]),
            node("Weights", vec![prop_double_array(weights)], vec![]),
            node(
                "Transform",
                vec![prop_double_array(&identity_matrix())],
                vec![],
            ),
            node(
                "TransformLink",
                vec![prop_double_array(&identity_matrix())],
                vec![],
            ),
        ],
    )
}

fn connection_node<'a>(source: i64, target: i64) -> NodeSpec<'a> {
    node(
        "C",
        vec![prop_string("OO"), prop_int64(source), prop_int64(target)],
        vec![],
    )
}

/// A two bone rig: a triangle, a bone, a bone under that one, and the
/// clusters that bind the vertices to the bones.
fn rigged_fbx_bytes() -> Vec<u8> {
    let geometry = node(
        "Geometry",
        vec![
            prop_int64(100),
            prop_string("QuadMesh"),
            prop_string("Mesh"),
        ],
        vec![
            node(
                "Vertices",
                vec![prop_double_array(&[
                    0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
                ])],
                vec![],
            ),
            node(
                "PolygonVertexIndex",
                vec![prop_int_array(&[0, 1, -2])],
                vec![],
            ),
        ],
    );
    let bone_a = node(
        "Model",
        vec![
            prop_int64(200),
            prop_string("BoneA"),
            prop_string("LimbNode"),
        ],
        vec![],
    );
    let bone_b = node(
        "Model",
        vec![
            prop_int64(201),
            prop_string("BoneB"),
            prop_string("LimbNode"),
        ],
        vec![],
    );
    let skin = node(
        "Deformer",
        vec![
            prop_int64(300),
            prop_string("Skin QuadMesh\u{0}\u{1}Deformer"),
            prop_string("Skin"),
        ],
        vec![],
    );
    let cluster_a = cluster_node(301, "Cluster BoneA", &[0, 2], &[1.0, 0.25]);
    let cluster_b = cluster_node(302, "Cluster BoneB", &[1, 2], &[1.0, 0.75]);
    let objects = node(
        "Objects",
        vec![],
        vec![geometry, bone_a, bone_b, skin, cluster_a, cluster_b],
    );
    let connections = node(
        "Connections",
        vec![],
        vec![
            connection_node(200, 301),
            connection_node(201, 302),
            connection_node(201, 200),
            connection_node(301, 300),
            connection_node(302, 300),
            connection_node(300, 100),
        ],
    );
    fbx_file_with_roots(&[&objects, &connections], FBX_VERSION_64)
}

#[test]
fn imports_a_two_bone_rig_with_its_weights_and_bind_poses() -> TestResult {
    let bytes = rigged_fbx_bytes();
    let skinned = import_fbx_skinned(&bytes)?;
    assert_eq!(skinned.len(), 1, "the rig cooks into one skinned mesh");
    let mesh = &skinned[0];
    assert_eq!(mesh.name, "QuadMesh");
    assert_eq!(mesh.positions.len(), 3);
    assert_eq!(mesh.positions[1], [1.0, 0.0, 0.0]);
    assert_eq!(mesh.indices, vec![0, 1, 2]);
    assert_eq!(
        mesh.bone_paths,
        vec!["BoneA".to_string(), "BoneA/BoneB".to_string()],
        "the bone path names the bone and the bone it hangs under"
    );
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    assert_eq!(
        mesh.inverse_bind_matrices,
        vec![identity, identity],
        "the bind matrices of the test rig are the identity"
    );
    assert_eq!(mesh.influences[0].bone_indices[0], 0);
    assert_eq!(mesh.influences[0].weights[0], 1.0);
    assert_eq!(mesh.influences[1].bone_indices[0], 1);
    assert_eq!(mesh.influences[1].weights[0], 1.0);
    assert_eq!(mesh.influences[2].bone_indices[0], 0);
    assert_eq!(mesh.influences[2].weights[0], 0.25);
    assert_eq!(mesh.influences[2].bone_indices[1], 1);
    assert_eq!(mesh.influences[2].weights[1], 0.75);
    for influence in &mesh.influences {
        let sum: f32 = influence.weights.iter().copied().sum();
        assert!(
            (sum - 1.0).abs() < 1e-6,
            "the weights of a vertex sum to one, they were {sum}"
        );
    }
    Ok(())
}

#[test]
fn a_rigged_fbx_imports_its_geometry_instead_of_refusing_the_rig() -> TestResult {
    let bytes = rigged_fbx_bytes();
    let meshes = import_fbx(&bytes)?;
    assert_eq!(meshes.len(), 1);
    assert_eq!(meshes[0].name, "QuadMesh");
    Ok(())
}
