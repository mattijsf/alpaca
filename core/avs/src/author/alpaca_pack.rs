// SPDX-License-Identifier: GPL-3.0-or-later

//! Original 12-preset AVS pack shipped with Alpaca, authored in code and serialized via
//! [`AvsWriter`].

use crate::author::builder::AvsAuthor;
use crate::author::pack_components::{
    bass_spin, blitter_feedback, blur, channel_shift, color_clip_below, color_modifier, colorfade,
    dot_grid, dynamic_movement, fade_out, grain, interferences, movement_builtin, movement_script,
    moving_particle, on_beat_clear, ring, roto_blitter, set_render_mode, starfield, super_scope,
    InterferencesSpec, ScopeScripts,
};
use crate::author::writer::AvsWriter;
use crate::preset::AvsPreset;

const PREFIX: &str = "alpaca - ";
const OLD_PREFIX: &str = "andamp - ";

/// Alpaca's built-in pack of 12 original `.avs` presets.
pub struct AlpacaPack;

impl AlpacaPack {
    /// Current installed directory name for the built-in pack.
    pub const NAME: &str = "Alpaca";
    /// Legacy directory name migrated to [`Self::NAME`].
    pub const OLD_NAME: &str = "AndAmp";
    /// Monotonic pack revision counter used by hosts to detect pack updates.
    pub const VERSION: u32 = 1;

    /// Maps a legacy `andamp - <title>.avs` filename to `alpaca - <title>.avs`, leaving user
    /// filenames unchanged.
    pub fn renamed(file: &str) -> String {
        if let Some(rest) = file.strip_prefix(OLD_PREFIX) {
            format!("{PREFIX}{rest}")
        } else {
            file.to_string()
        }
    }

    /// Returns all 12 `(filename, .avs bytes)` entries in their unshuffled playback order.
    pub fn files() -> Vec<(&'static str, Vec<u8>)> {
        presets()
            .into_iter()
            .map(|(name, preset)| (name, AvsWriter::write(&preset)))
            .collect()
    }
}

fn presets() -> Vec<(&'static str, AvsPreset)> {
    vec![
        ("alpaca - neon cage.avs", neon_cage()),
        ("alpaca - lissajous silk.avs", lissajous_silk()),
        ("alpaca - starburst.avs", starburst()),
        ("alpaca - ion tunnel.avs", ion_tunnel()),
        ("alpaca - magma bore.avs", magma_bore()),
        ("alpaca - warp gate.avs", warp_gate()),
        ("alpaca - neon spokes.avs", neon_spokes()),
        ("alpaca - borealis.avs", borealis()),
        ("alpaca - bloom reactor.avs", bloom_reactor()),
        ("alpaca - event horizon.avs", event_horizon()),
        ("alpaca - ion lattice.avs", ion_lattice()),
        ("alpaca - dynamo.avs", dynamo()),
    ]
}

fn neon_cage() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            roto_blitter(33, 35, 1, 1, 26, 1),
            blur(2, 0),
            fade_out(12, 0x00_0000),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=384;\nrx=0.62; ry=0.21;\nkick=1; krx=0; kry=0",
                    frame: concat!(
                        "rx=rx+0.011+krx;\n",
                        "ry=ry+0.0163+kry;\n",
                        "krx=krx*0.9;\n",
                        "kry=kry*0.9;\n",
                        "kick=1+(kick-1)*0.88;\n",
                        "cx=cos(rx); sx=sin(rx);\n",
                        "cy=cos(ry); sy=sin(ry);\n",
                        "m00=cy; m01=sx*sy; m02=cx*sy;\n",
                        "m11=cx; m12=-sx;\n",
                        "m20=-sy; m21=sx*cy; m22=cx*cy;\n",
                        "sc=0.5*kick;\n",
                        "ha=h/w;\n",
                        "cr=red; cg=green; cb=blue"
                    ),
                    beat: "kick=1.42;\nkrx=0.05;\nkry=-0.041",
                    point: concat!(
                        "k=floor(i*383+0.5);\n",
                        "e=floor(k/32);\n",
                        "j=k-e*32;\n",
                        "p=j/15.5-1;\n",
                        "axis=floor(e/4);\n",
                        "c=e-axis*4;\n",
                        "u=(c%2)*2-1;\n",
                        "f2=(floor(c/2)%2)*2-1;\n",
                        "a0=equal(axis,0);\n",
                        "a1=equal(axis,1);\n",
                        "a2=1-a0-a1;\n",
                        "px=a0*p+(1-a0)*u;\n",
                        "py=a1*p+a0*u+a2*f2;\n",
                        "pz=a2*p+(1-a2)*f2;\n",
                        "wob=1+0.22*abs(v)*abs(p);\n",
                        "px=px*wob; py=py*wob; pz=pz*wob;\n",
                        "tx=(px*m00+py*m01+pz*m02)*sc;\n",
                        "ty=(py*m11+pz*m12)*sc;\n",
                        "tz=(px*m20+py*m21+pz*m22)*sc;\n",
                        "cz=max(tz+2.6,0.35);\n",
                        "x=tx*1.6/cz*ha;\n",
                        "y=ty*1.6/cz;\n",
                        "fog=max(0.12,min(1,(3.3-cz)*0.7));\n",
                        "red=cr*fog; green=cg*fog; blue=cb*fog;\n",
                        "skip=below(j,0.5)"
                    ),
                },
                2,
                &[0x00_E8FF, 0xFF_3CC8],
                1,
            ),
        ],
    )
}

fn lissajous_silk() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            movement_builtin(12, 1, 0),
            blur(2, 1),
            fade_out(9, 0x00_0000),
            dot_grid(&[0x1A_2A50], 14, 96, -64),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: concat!(
                        "n=360;\n",
                        "fa=2; fb=3; fc=1;\n",
                        "ta=3; tb=4; tc=2;\n",
                        "pick=1;\n",
                        "p1=0; p2=0; p3=0;\n",
                        "amp=1; kp=0;\n",
                        "rx=0.4; ry=0.9"
                    ),
                    frame: concat!(
                        "p1=p1+0.019+kp;\n",
                        "p2=p2+0.023+kp;\n",
                        "p3=p3+0.011+kp;\n",
                        "kp=kp*0.9;\n",
                        "fa=fa+(ta-fa)*0.04;\n",
                        "fb=fb+(tb-fb)*0.04;\n",
                        "fc=fc+(tc-fc)*0.04;\n",
                        "amp=1+(amp-1)*0.9;\n",
                        "rx=rx+0.007;\n",
                        "ry=ry+0.0093;\n",
                        "cx=cos(rx); sx=sin(rx);\n",
                        "cy=cos(ry); sy=sin(ry);\n",
                        "m00=cy; m01=sx*sy; m02=cx*sy;\n",
                        "m11=cx; m12=-sx;\n",
                        "m20=-sy; m21=sx*cy; m22=cx*cy;\n",
                        "ha=h/w;\n",
                        "cr=red; cg=green; cb=blue"
                    ),
                    beat: concat!(
                        "pick=(pick+1)%4;\n",
                        "q0=equal(pick,0);\n",
                        "q1=equal(pick,1);\n",
                        "q2=equal(pick,2);\n",
                        "q3=1-q0-q1-q2;\n",
                        "ta=q0*2+q1*3+q2*5+q3*3;\n",
                        "tb=q0*3+q1*4+q2*2+q3*5;\n",
                        "tc=q0*1+q1*2+q2*3+q3*4;\n",
                        "amp=1.35;\n",
                        "kp=0.05"
                    ),
                    point: concat!(
                        "k=floor(i*359+0.5);\n",
                        "st=floor(k/180);\n",
                        "j=k-st*180;\n",
                        "q=j/179;\n",
                        "th=q*6.283185;\n",
                        "off=st*0.22;\n",
                        "sx1=sin(fa*th+p1+off);\n",
                        "sy1=sin(fb*th+p2+off*1.3);\n",
                        "sz1=sin(fc*th+p3-off);\n",
                        "r1=(0.72+0.05*v)*amp;\n",
                        "px=sx1*r1;\n",
                        "py=sy1*r1*0.8;\n",
                        "pz=sz1*r1;\n",
                        "tx=px*m00+py*m01+pz*m02;\n",
                        "ty=py*m11+pz*m12;\n",
                        "tz=px*m20+py*m21+pz*m22;\n",
                        "cz=max(tz+2.2,0.35);\n",
                        "x=tx*1.55/cz*ha;\n",
                        "y=ty*1.55/cz;\n",
                        "fog=max(0.1,min(1,(2.9-cz)*0.8));\n",
                        "fog=fog*(1-0.25*st);\n",
                        "red=cr*fog; green=cg*fog; blue=cb*fog;\n",
                        "skip=below(j,0.5)"
                    ),
                },
                2,
                &[0xFF_B428, 0x28_E0C8],
                1,
            ),
        ],
    )
}

fn starburst() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            on_beat_clear(0xFF_FFFF, 1, 8),
            blitter_feedback(28, 22, 1),
            blur(1, 0),
            fade_out(15, 0x00_0914),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=240;\nrot=0; sdir=1;\npk=1; vk=0; bt=0",
                    frame: concat!(
                        "bt=bt+0.021;\n",
                        "rot=rot+(0.0065+vk)*sdir;\n",
                        "vk=vk*0.86;\n",
                        "pk=1+(pk-1)*0.87;\n",
                        "ha=h/w"
                    ),
                    beat: "sdir=-sdir;\nvk=0.11;\npk=1.55",
                    point: concat!(
                        "k=floor(i*239+0.5);\n",
                        "ray=floor(k/2);\n",
                        "tip=k%2;\n",
                        "fr=ray/119;\n",
                        "sv=min(1,abs(v)*1.2);\n",
                        "an=fr*12.56637+rot;\n",
                        "len=0.10+0.05*sin(bt*1.7+fr*18.85)+0.80*sv*pk;\n",
                        "rr=0.14+tip*len;\n",
                        "x=cos(an)*rr*ha;\n",
                        "y=sin(an)*rr;\n",
                        "sv2=min(1,sv*pk);\n",
                        "red=0.55+0.45*sv2;\n",
                        "green=0.34+0.62*sv2;\n",
                        "blue=0.18+0.82*sv2;\n",
                        "skip=1-tip"
                    ),
                },
                2,
                &[0xFF_C864],
                1,
            ),
        ],
    )
}

fn ion_tunnel() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            dynamic_movement(
                ScopeScripts {
                    init: "kick=0;dir=1;zm=0.962;tw=0.02",
                    frame: "kick=kick*0.93;zm=0.962-0.030*kick;tw=dir*(0.020+0.080*kick)",
                    beat: "kick=1;dir=if(above(rand(4),0),dir,-dir)",
                    point: "d=d*zm;r=r+tw*(1.35-d)",
                },
                0,
                24,
                18,
                0,
            ),
            blur(2, 0),
            fade_out(11, 0x00_0000),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=180;t=0;kick=0",
                    frame: concat!(
                        "kick=kick*0.90;\n",
                        "t=t+0.03+0.09*kick;\n",
                        "rad=0.20+0.06*sin(t*0.47)+0.22*kick;\n",
                        "red=0.10+0.10*sin(t*0.40);\n",
                        "green=0.55+0.25*sin(t*0.31+2.0);\n",
                        "blue=1.0;\n",
                        "red=red+kick*(1-red);\n",
                        "green=green+kick*(1-green);\n",
                        "blue=blue+kick*(1-blue)"
                    ),
                    beat: "kick=1",
                    point: "a=i*6.283+t*0.5;rr=rad+0.10*v;x=cos(a)*rr*0.75;y=sin(a)*rr",
                },
                2,
                &[0x40_E0FF],
                1,
            ),
            moving_particle(0x66_C8FF, 14, 6, 26),
            color_clip_below(0x10_1010, 0x00_0000),
        ],
    )
}

fn magma_bore() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            movement_script("r=r-0.055*(1.35-d);d=d*1.045+0.002", 0, 0),
            blitter_feedback(32, 25, 1),
            fade_out(13, 0x18_0000),
            bass_spin(0xFF_2A00, 0xFF_8C1E),
            moving_particle(0xFF_B030, 20, 7, 36),
            grain(7),
            color_modifier(
                "red=red*(0.60+0.40*red);green=green*green*(0.85+0.15*green);blue=blue*blue*0.70",
            ),
        ],
    )
}

fn warp_gate() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            roto_blitter(29, 34, 1, 2, 25, 1),
            blur(2, 0),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=360;t=0;kick=0",
                    frame: concat!(
                        "kick=kick*0.92;\n",
                        "t=t+0.011+0.028*kick;\n",
                        "c0r=0.85+0.15*kick;\n",
                        "c0g=0.45+0.55*kick;\n",
                        "c0b=1.0;\n",
                        "c1r=0.45+0.55*kick;\n",
                        "c1g=1.0;\n",
                        "c1b=0.65+0.35*kick"
                    ),
                    beat: "kick=1",
                    point: concat!(
                        "ri=floor(i*2.999);\n",
                        "f=i*2.999-ri;\n",
                        "a=f*6.283;\n",
                        "p=t*0.9+ri*0.3333;\n",
                        "p=p-floor(p);\n",
                        "rr=0.06+p*p*1.15+0.05*v;\n",
                        "q=1-p;\n",
                        "cx=0.22*sin(t*0.8+ri*2.1)*q;\n",
                        "cy=0.18*cos(t*0.63+ri*2.1)*q;\n",
                        "x=(cos(a)*rr+cx)*0.75;\n",
                        "y=sin(a)*rr+cy;\n",
                        "g=0.35+0.65*p;\n",
                        "sel=ri-floor(ri*0.5)*2;\n",
                        "red=g*if(equal(sel,0),c0r,c1r);\n",
                        "green=g*if(equal(sel,0),c0g,c1g);\n",
                        "blue=g*if(equal(sel,0),c0b,c1b);\n",
                        "skip=below(f,0.012)"
                    ),
                },
                2,
                &[0xFF_FFFF],
                1,
            ),
            starfield(0xFF_FFFF, 5.0, 1800, 1, 13.0, 18),
            interferences(InterferencesSpec {
                layers: 3,
                distance: 2,
                alpha: 255,
                rotation: 2,
                additive: 0,
                on_beat_distance: 14,
                on_beat_alpha: 200,
                on_beat_rotation: 40,
                on_beat_speed: 0.12,
            }),
            color_clip_below(0x06_0606, 0x00_0000),
        ],
    )
}

fn neon_spokes() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            fade_out(12, 0x00_0000),
            blitter_feedback(29, 18, 1),
            blur(2, 1),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=240; t=0; kick=0;",
                    frame: "t=t+0.008+kick*0.04; kick=kick*0.88;",
                    beat: "kick=1;",
                    point: concat!(
                        "idx=floor(i*239.999);\n",
                        "bar=floor(idx*0.5);\n",
                        "tip=idx-bar*2;\n",
                        "a=bar*0.05236+t;\n",
                        "va=abs(v);\n",
                        "rr=0.30+0.02*sin(a*3-t*2)+tip*(0.05+va*0.45+kick*0.12);\n",
                        "x=cos(a)*rr*0.75;\n",
                        "y=sin(a)*rr;\n",
                        "skip=equal(tip,0);\n",
                        "red=min(1,0.15+va*0.9+kick*0.4);\n",
                        "green=min(1,0.5+kick*0.5);\n",
                        "blue=1;"
                    ),
                },
                2,
                &[0x40_C8FF],
                1,
            ),
            ring(&[0x30_50FF], 9),
            moving_particle(0xFF_50D0, 10, 9, 34),
        ],
    )
}

fn borealis() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            fade_out(5, 0x02_0408),
            dynamic_movement(
                ScopeScripts {
                    init: "t=0; warp=0;",
                    frame: "t=t+0.015; warp=warp*0.92;",
                    beat: "warp=min(warp+0.7,1.3);",
                    point: "x=x+(0.006+0.028*warp)*sin(y*3.5+t*1.3+x*1.8); y=y+0.012+0.006*warp;",
                },
                1,
                24,
                18,
                0,
            ),
            blur(2, 0),
            starfield(0x90_A8FF, 1.5, 900, 1, 4.0, 30),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=196;t1=0;t2=0;lift=0",
                    frame: "t1=t1+0.021;t2=t2+0.013;lift=lift*0.90",
                    beat: "lift=0.35",
                    point: concat!(
                        "x=i*2-1;\n",
                        "wave=sin(i*9.4+t1)*0.5+sin(i*17.3-t2)*0.3;\n",
                        "y=0.15-0.35*lift-0.22*wave-0.25*abs(v);\n",
                        "glow=0.55+0.45*wave;\n",
                        "red=0.15*glow;\n",
                        "green=0.75*glow+0.25*lift;\n",
                        "blue=0.45+0.35*glow"
                    ),
                },
                2,
                &[0x40_FF9C],
                1,
            ),
            colorfade([4, -6, -8], [8, -12, -10]),
        ],
    )
}

fn bloom_reactor() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            fade_out(7, 0x00_0000),
            roto_blitter(30, 35, 1, 2, 22, 1),
            on_beat_clear(0xFF_FFFF, 1, 4),
            set_render_mode(1, 1),
            super_scope(
                ScopeScripts {
                    init: "n=220; env=0.45; rot=0; ph=0; k=4; t=0;",
                    frame: "t=t+0.011; env=max(env*0.93,0.40); rot=rot+0.006+env*0.03;",
                    beat: "env=1; k=3+floor(rand(4)); ph=ph+0.9;",
                    point: concat!(
                        "a=i*6.2832;\n",
                        "va=abs(v);\n",
                        "rr=env*(0.2+0.3*va)*(0.55+0.45*cos(a*k+ph));\n",
                        "x=cos(a+rot)*rr*0.75;\n",
                        "y=sin(a+rot)*rr;\n",
                        "red=1;\n",
                        "green=0.2+env*0.55;\n",
                        "blue=0.25+va*0.6;"
                    ),
                },
                2,
                &[0xFF_60A0],
                1,
            ),
            interferences(InterferencesSpec {
                layers: 3,
                distance: 2,
                alpha: 255,
                rotation: 2,
                additive: 0,
                on_beat_distance: 22,
                on_beat_alpha: 200,
                on_beat_rotation: 40,
                on_beat_speed: 0.12,
            }),
            grain(12),
            color_clip_below(0x18_1818, 0x00_0000),
        ],
    )
}

fn event_horizon() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            blitter_feedback(27, 10, 1),
            fade_out(10, 0x00_0000),
            colorfade([-6, 4, -10], [-10, 8, -14]),
            starfield(0xC8_E8FF, 5.0, 1800, 1, 14.0, 18),
            moving_particle(0xFF_7818, 20, 9, 42),
            color_clip_below(0x0C_0C10, 0x00_0000),
        ],
    )
}

fn ion_lattice() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            roto_blitter(31, 34, 1, 2, 31, 0),
            fade_out(8, 0x00_0000),
            blur(2, 0),
            channel_shift(1018, 1),
            dot_grid(&[0x00_E0FF, 0x00_80FF], 11, 160, -96),
            dot_grid(&[0xFF_30C0, 0xB0_30FF], 13, -224, 64),
            super_scope(
                ScopeScripts {
                    init: "n=160;t=0;kick=0;drift=0.011",
                    frame: "t=t+drift+kick*0.02;kick=kick*0.90",
                    beat: "kick=1",
                    point: concat!(
                        "ph=i*6.283;\n",
                        "r=0.5+0.1*sin(ph*3+t*2.6)+0.22*kick*sin(ph*5-t*8)+v*0.1;\n",
                        "x=0.75*r*cos(ph+t);\n",
                        "y=r*sin(ph+t);\n",
                        "red=0.6+0.4*sin(ph+t);\n",
                        "green=0.35+0.35*sin(ph*2-t*1.7);\n",
                        "blue=1"
                    ),
                },
                2,
                &[0xFF_FFFF],
                1,
            ),
        ],
    )
}

fn dynamo() -> AvsPreset {
    AvsAuthor::preset(
        false,
        vec![
            movement_builtin(6, 1, 0),
            blur(2, 1),
            fade_out(7, 0x00_0000),
            dot_grid(&[0x18_2840], 16, 48, -32),
            bass_spin(0xFF_A000, 0x00_C8FF),
            ring(&[0xFF_FFFF, 0xFF_D890], 13),
            interferences(InterferencesSpec {
                layers: 3,
                distance: 5,
                alpha: 255,
                rotation: 2,
                additive: 0,
                on_beat_distance: 22,
                on_beat_alpha: 255,
                on_beat_rotation: 12,
                on_beat_speed: 0.1,
            }),
            color_clip_below(0x10_1010, 0x00_0000),
        ],
    )
}
