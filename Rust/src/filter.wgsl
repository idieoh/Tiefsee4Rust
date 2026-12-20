// Lanczos kernel adapted from Tiefsee4 a2726cb, shaders/lanczos3.wgsl.
// Copyright (C) 2021-2026 hbl917070. MIT, see licenses/Tiefsee4-MIT.txt.
// Native viewport sampling, rotation, mip-level selection and alpha bounds added.
struct View {
    center_zoom_turn: vec4<f32>,
    image_origin: vec4<f32>,
    span_mode: vec4<f32>,
}
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm,write>;
@group(0) @binding(2) var trilinear: sampler;
@group(0) @binding(3) var<uniform> view: View;
fn sinc(x:f32) -> f32 {
    if abs(x)<0.00001 {return 1.0;}
    let px=3.141592653589793*x;
    return sin(px)/px;
}
fn lanczos(d:f32) -> f32 {
    if abs(d)>=3.0 {return 0.0;}
    return sinc(d)*sinc(d/3.0);
}
@compute @workgroup_size(8,8)
fn mip(@builtin(global_invocation_id) id:vec3<u32>){
    let size=textureDimensions(dst);
    if any(id.xy>=size) {return;}
    let uv=(vec2<f32>(id.xy)+0.5)/vec2<f32>(size);
    textureStore(dst,vec2<i32>(id.xy),textureSampleLevel(src,trilinear,uv,0.0));
}
@compute @workgroup_size(8,8)
fn render(@builtin(global_invocation_id) id:vec3<u32>){
    if any(id.xy>=textureDimensions(dst)) {return;}
    let pos=vec2<i32>(id.xy);
    let p=view.center_zoom_turn;
    var d=(vec2<f32>(pos)+0.5-p.xy)/p.z;
    let flags=u32(p.w);
    if (flags & 4u) != 0u { d.x = -d.x; }
    if (flags & 8u) != 0u { d.y = -d.y; }
    switch (flags & 3u) {
        case 1u:{d=vec2<f32>(d.y,-d.x);}
        case 2u:{d=-d;}
        case 3u:{d=vec2<f32>(-d.y,d.x);}
        default:{}
    }
    let uv=(d+view.image_origin.xy*0.5-view.image_origin.zw)/view.span_mode.xy;
    if any(uv<vec2<f32>(0.0))||any(uv>=vec2<f32>(1.0)){
        textureStore(dst,pos,vec4<f32>(0.));return;
    }
    let dims=textureDimensions(src,0);
    let ratio=vec2<f32>(dims)/(p.z*view.span_mode.xy);
    let scale=max(ratio.x,ratio.y);
    if view.span_mode.z<0.5 || abs(scale-1.0)<0.00001 {
        textureStore(dst,pos,textureLoad(src,min(vec2<i32>(uv*vec2<f32>(dims)),vec2<i32>(dims)-1),0));return;
    }
    let lod=clamp(log2(scale),0.,view.span_mode.w);
    if view.span_mode.z<1.5 {
        textureStore(dst,pos,textureSampleLevel(src,trilinear,uv,lod));return;
    }
    // Reduce the input footprint with the mip pyramid before the final filter.
    let level=i32(floor(lod));
    let size=vec2<i32>(textureDimensions(src,level));
    let c=uv*vec2<f32>(size)-0.5;
    let f=clamp(exp2(f32(level))/scale,0.5,1.);
    let lo=vec2<i32>(ceil(c-3.0/f));
    let hi=vec2<i32>(floor(c+3.0/f));
    var sum=vec4<f32>(0.0);
    var weight=0.;
    for(var y=lo.y;y<=hi.y;y++){
        let wy=lanczos((c.y-f32(y))*f);
        for(var x=lo.x;x<=hi.x;x++){
            let a=wy*lanczos((c.x-f32(x))*f);
            sum+=a*textureLoad(src,clamp(vec2<i32>(x,y),vec2<i32>(0),size-1),level);
            weight+=a;
        }
    }
    let rgba=sum/max(weight,0.00001);
    textureStore(dst,pos,vec4<f32>(clamp(rgba.rgb,vec3<f32>(0.),vec3<f32>(max(0.,rgba.a))),rgba.a));
}
