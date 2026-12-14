# Coffee Break: a small example for music-coder.
name  = Coffee Break
meter = 4/4
tempo = 100
key   = f major

# A two-bar riff, played twice, then a turnaround.
&riff = c5 ~ a4 c5^ | d5 . c5 ~
&turn = [bb4 a4] g4 [f4 g4] a4 | f4 . . ~

lead  = piano         | &riff*2 | &turn
bass  = acoustic_bass | f2 . c3 . | bb2 . f2 . | f2 . c3 . | bb2 . f2 . | c3 . g2 . | f2 . . ~
chords = string_ensemble_1 | [f3,a3,c4] . . . | [bb3,d4,f4] . . . | [f3,a3,c4] . . . | [bb3,d4,f4] . . . | [c4,e4,g4] . . . | [f3,a3,c4] . . ~
drums = drums         | [bd,hh]^ hh [sn,hh] hh | [bd,hh] hh [sn,hh] [hh hh] | [bd,hh]^ hh [sn,hh] hh | [bd,hh] hh [sn,hh] [hh hh] | [bd,hh] hh [sn,hh] hh | [bd,cymc]^ ~ ~ ~
