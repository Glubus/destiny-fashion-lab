
// The color the shader blends over the scene: already lit and exposed
// (cb13[1]), premultiplied by its alpha.
void main()
{
    game_inputs();
    game_pixel();
    outColor.rgb = color_mapping(tone_mapping(max(o0.rgb, 0.0)));
    outColor.a = saturate(o0.a);
}
