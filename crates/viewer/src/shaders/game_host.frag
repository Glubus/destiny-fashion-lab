// The host of the game's own pixel shaders (tgx's effect tables, see
// game.rs): what they read, in Bungie's axes, and the engine's texture
// registers as texture arrays. The shader's module follows: its constant
// buffers (cbN) and textures (tN), then game_pixel(), which reads v0..vN
// and writes o0..o2.

// The translation's bit casts: temporaries are untyped there.
#define F uintBitsToFloat
#define U floatBitsToUint
#define saturate(a) clamp(a, 0.0, 1.0)

precision highp sampler2DArray;

in vec3 pos;
in vec3 nor;
in vec3 tang;
in vec3 bitang;
in vec2 uvs;
in vec2 uvs2;
in vec4 vColor;
// The vertex's dye slot (0..5), which the dye slot plate defers to.
in float vSlot;

uniform vec3 cameraPosition;
// t0..t3: the item's diffuse, normal, gearstack and dye slot plates.
uniform sampler2DArray gamePlates;
// t4..t9: detail diffuse and normal of the armor, cloth and suit dyes.
uniform sampler2DArray gameDetails;
// Bit N set: register tN holds sRGB data, which the game reads linear.
uniform uint gameSrgb;

layout (location = 0) out vec4 outColor;

// The shader's outputs: the G-buffer (o0..o2) or the blended color (o0).
vec4 o0, o1, o2;
// Its inputs: TEXCOORD0..4 and 8 of the game's vertex shader.
vec4 gameNormal, gameTangent, gameBitangent, gameUv, gamePosition, gameColor;

vec3 srgbToLinear(vec3 c)
{
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
}

// A texel of register `slot`, as the game's sampler returns it.
vec4 game_decode(uint slot, vec4 color)
{
    return ((gameSrgb >> slot) & 1u) != 0u ? vec4(srgbToLinear(color.rgb), color.a) : color;
}

// A texel of the dye slot plate as the game's own texture holds it. The
// TGX's sets its alpha where it names a slot (red, green and blue as
// gear_common.frag's dyeLayer() reads them) and defers to the vertex's slot
// elsewhere; the game's names every slot: x set for a secondary layer, y
// from the cloth on, y and z for the suit.
vec4 game_dyeslot(vec4 tgx)
{
    int layer = int(vSlot);
    bvec3 set = greaterThan(tgx.rgb, vec3(0.5));
    if (tgx.a > 0.5 && any(set))
    {
        if (all(set)) layer = 5;
        else if (!set.r && set.b) layer = 4;
        else if (set.r && set.g) layer = 3;
        else if (set.g) layer = 2;
        else if (set.r && !set.g) layer = 1;
        else layer = 0;
    }
    if (layer < 0 || layer > 5) return vec4(0.0);
    int channel = layer / 2;
    return vec4(float(layer % 2), channel >= 1 ? 1.0 : 0.0, channel == 2 ? 1.0 : 0.0, 1.0);
}

// Bungie's axes (Z up) of a vector of the viewer (Y up, Bungie's (x, y, z)
// stored as (y, z, x)), and back.
vec3 bungie(vec3 v)
{
    return v.zxy;
}

vec3 viewer_axes(vec3 v)
{
    return v.yzx;
}

void game_inputs()
{
    gameNormal = vec4(bungie(normalize(nor)), 0.0);
    gameTangent = vec4(bungie(normalize(tang)), 1.0);
    // w: the vertex's dye slot, the layer of the shaders without a dye
    // slot plate.
    gameBitangent = vec4(bungie(normalize(bitang)), clamp(vSlot, 0.0, 5.0));
    gameUv = vec4(uvs, uvs2);
    gamePosition = vec4(bungie(pos), 1.0);
    gameColor = vColor;
    o0 = vec4(0.0);
    o1 = vec4(0.5, 0.5, 1.0, 0.0);
    o2 = vec4(0.0, 0.5, 0.0, 0.0);
}
