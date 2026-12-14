"""Draws the stick figures of the Pose tab's tiles and prints `src/glyphs.rs`.

    python crates/dfl-types/tools/glyphs.py > crates/dfl-types/src/glyphs.rs

Needs numpy and the network (Bungie's D1 skeleton and animations, cached in
`target/d1`). Poses are read from `src/pose.rs` (`ReadyPose` tables) and
animations from `src/motion.rs`; each animation is drawn at the share of
its loop set in `SHARES`, else at the frame furthest from its first one
(hands and feet), where the gesture shows most. Figures are seen from the
front, turned a little so that limbs reaching forward show.
"""
import json, math, os, re, sys, urllib.request
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
CACHE = os.path.join(ROOT, 'target', 'd1')
CDN = 'https://www.bungie.net/common/destiny_content/animations/'

# Animation id -> the share of its loop to draw, picked by eye.
SHARES = {
    'wave': 2 / 6, 'thumbs_up': 3 / 6, 'clap': 2 / 6, 'shrug': 2 / 6, 'bow': 3 / 6,
    'cheer': 1 / 6, 'praise': 3 / 6, 'jazz_hands': 4 / 6, 'dance': 2 / 6,
    'mix_it_up': 1 / 6, 'kick_dance': 1 / 6, 'toe_tap': 2 / 6,
}
# Shares tried for the others.
CANDIDATES = [k / 24 for k in range(24)]
# Bones whose travel from the first frame tells how much a frame shows.
REACH = ['b_l_hand', 'b_r_hand', 'b_l_foot', 'b_r_foot']
POSES = [
    ('relaxed', 'RELAXED'), ('hand_on_hip', 'HAND_ON_HIP'), ('crossed_legs', 'CROSSED_LEGS'),
    ('presenting', 'PRESENTING'), ('reset', None),
]


def animations():
    """(id, clip) of each animation of `src/motion.rs`, in its order."""
    text = open(os.path.join(HERE, '..', 'src', 'motion.rs'), encoding='utf-8').read()
    return re.findall(r'(?:emote|dance)\("(\w+)", "[^"]*", "(\w+)"\)', text)


SCALE = 34.0      # pixels per meter
GROUND = 84.0     # y of the soles
CENTER = 32.0     # x of the pelvis
YAW = math.radians(40)
LINES = [  # polylines of bones
    ['b_pelvis', 'b_spine_1', 'b_spine_2', 'b_spine_3', 'b_neck_1', 'b_neck_2', 'b_head'],
    ['b_l_hand', 'b_l_forearm', 'b_l_upperarm', 'b_neck_1', 'b_r_upperarm', 'b_r_forearm', 'b_r_hand'],
    ['b_l_toe', 'b_l_foot', 'b_l_calf', 'b_l_thigh', 'b_pelvis', 'b_r_thigh', 'b_r_calf', 'b_r_foot', 'b_r_toe'],
]


def fetch(name):
    os.makedirs(CACHE, exist_ok=True)
    path = os.path.join(CACHE, name)
    if not os.path.exists(path):
        with open(path, 'wb') as f:
            f.write(urllib.request.urlopen(CDN + name, timeout=60).read())
    return json.loads(open(path, 'rb').read().decode('utf-8-sig'))


def quat(q):
    x, y, z, w = q
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])


def swap(v):  # Bungie (x, y, z, ...) -> (y, z, x, ...)
    return [v[1], v[2], v[0]] + list(v[3:])


def frame4(rot, t):
    m = np.eye(4)
    m[:3, :3] = rot
    m[:3, 3] = t
    return m


sk = fetch('destiny_player_skeleton.js')['definition']
BONES = [dict(name=n['name']['string'], parent=n['parent_node_index'], t=np.array(swap(tr['ts'][:3])),
              rot=quat(swap(tr['r'])))
         for n, tr in zip(sk['nodes'], sk['default_object_space_transforms'])]
INDEX = {b['name']: i for i, b in enumerate(BONES)}
REST = [frame4(b['rot'], b['t']) for b in BONES]
REST_LOCAL = [np.linalg.inv(REST[b['parent']]) @ REST[i] if b['parent'] >= 0 else REST[i]
              for i, b in enumerate(BONES)]


def clip_positions(name, share):
    """Bone positions in the frame `share` of the way through clip `name`."""
    a = fetch(f'destiny_player_animation_{name}.js')[0]
    frame = round(share * (a['frame_count'] - 1))
    local = [m.copy() for m in REST_LOCAL]
    for data, f in ((a['static_bone_data'], 0), (a['animated_bone_data'], frame)):
        fr = data['transform_stream_header']['streams']['frames'][f]
        for k, b in enumerate(data['rotation_control_map']):
            local[b][:3, :3] = quat(swap(fr['rotations'][k]))
        for k, b in enumerate(data['translation_control_map']):
            local[b][:3, 3] = swap(fr['translations'][k])
    world = []
    for i, b in enumerate(BONES):
        world.append(world[b['parent']] @ local[i] if b['parent'] >= 0 else local[i])
    return {b['name']: world[i][:3, 3] for i, b in enumerate(BONES)}


def rot(d):
    x, y, z = np.radians(d)
    rx = np.array([[1, 0, 0], [0, np.cos(x), -np.sin(x)], [0, np.sin(x), np.cos(x)]])
    ry = np.array([[np.cos(y), 0, np.sin(y)], [0, 1, 0], [-np.sin(y), 0, np.cos(y)]])
    rz = np.array([[np.cos(z), -np.sin(z), 0], [np.sin(z), np.cos(z), 0], [0, 0, 1]])
    return ry @ rx @ rz


def pose_positions(joints):
    """Bone positions with `joints` (bone -> degrees about x, y, z) turned, as the viewer does."""
    matrices = []
    for b in BONES:
        d = np.eye(4)
        d[:3, :3] = rot(joints.get(b['name'], (0, 0, 0)))
        t = np.eye(4); t[:3, 3] = b['t']
        ti = np.eye(4); ti[:3, 3] = -b['t']
        local = t @ d @ ti
        matrices.append(matrices[b['parent']] @ local if b['parent'] >= 0 else local)
    return {b['name']: (matrices[i] @ np.append(b['t'], 1))[:3] for i, b in enumerate(BONES)}


def ready_poses():
    text = open(os.path.join(HERE, '..', 'src', 'pose.rs'), encoding='utf-8').read()
    poses = {}
    for name, body in re.findall(r'const (\w+): ReadyPose = ReadyPose \{\s*joints: &\[(.*?)\],\s*curl', text, re.S):
        poses[name] = {bone: [float(v) for v in angles.split(',')]
                       for bone, angles in re.findall(r'\("(\w+)", \[([^\]]*)\]\)', body)}
    return poses


def project(p):
    x = p[0] * math.cos(YAW) - p[2] * math.sin(YAW)
    return x, p[1]


def glyph(positions):
    ground = REST_GROUND
    center = project(positions['b_pelvis'])[0]

    def screen(name):
        x, y = project(positions[name])
        return round(CENTER + (x - center) * SCALE, 1), round(GROUND - (y - ground) * SCALE, 1)

    path = ''
    for line in LINES:
        points = [screen(n) for n in line]
        path += 'M' + ' L'.join(f'{x:g} {y:g}' for x, y in points) + ' '
    neck, head = positions['b_neck_2'], positions['b_head']
    away = (head - neck) / np.linalg.norm(head - neck)
    x, y = project(head + away * 0.09)
    return (round(CENTER + (x - center) * SCALE, 1), round(GROUND - (y - ground) * SCALE, 1)), path.strip()


REST_GROUND = min(b['t'][1] for b in BONES if b['name'] in ('b_l_toe', 'b_r_toe', 'b_l_foot', 'b_r_foot'))


def telling_frame(clip):
    """The positions of the frame of `clip` furthest from its first one, each
    bone measured from the pelvis so that walking off does not count."""
    def relative(positions):
        return {n: positions[n] - positions['b_pelvis'] for n in REACH}
    first = relative(clip_positions(clip, 0))
    best, best_reach = None, -1.0
    for share in CANDIDATES:
        positions = clip_positions(clip, share)
        moved = relative(positions)
        reach = sum(float(np.linalg.norm(moved[n] - first[n])) for n in REACH)
        if reach > best_reach:
            best, best_reach = positions, reach
    return best


def main():
    poses = ready_poses()
    out = ['//! Stick figures for the Pose tab\'s tiles, in a 64×88 box.',
           '//!',
           '//! Generated by `tools/glyphs.py` from the poses of `pose.rs` and a frame of each',
           '//! animation of `motion.rs`; run it again when either changes.',
           '',
           '/// A figure: the center of its head, and its limbs as an SVG path.',
           '#[derive(Debug, Clone, Copy, Default, PartialEq)]',
           'pub struct Glyph {',
           '    pub head: [f32; 2],',
           '    pub path: &\'static str,',
           '}',
           '',
           '/// The figure of a pose or an animation, by key; blank for a key that has none.',
           '#[must_use]',
           'pub fn of(key: &str) -> Glyph {',
           '    GLYPHS',
           '        .iter()',
           '        .find(|(k, _)| *k == key)',
           '        .map(|(_, glyph)| *glyph)',
           '        .unwrap_or_default()',
           '}',
           '',
           '/// Every key that has a figure.',
           '#[cfg(test)]',
           'pub(crate) fn keys() -> impl Iterator<Item = &\'static str> {',
           '    GLYPHS.iter().map(|(key, _)| *key)',
           '}',
           '']
    entries = []
    for key, const in POSES:
        positions = pose_positions(poses[const] if const else {})
        entries.append((key,) + glyph(positions))
    for key, clip in animations():
        share = SHARES.get(key)
        positions = clip_positions(clip, share) if share is not None else telling_frame(clip)
        entries.append((key,) + glyph(positions))
    out.append(f'const GLYPHS: [(&str, Glyph); {len(entries)}] = [')
    for key, head, path in entries:
        out += [f'    (', f'        "{key}",', '        Glyph {',
                f'            head: [{head[0]:.1f}, {head[1]:.1f}],',
                f'            path: "{path}",', '        },', '    ),']
    out.append('];')
    print('\n'.join(out))


if __name__ == '__main__':
    main()
