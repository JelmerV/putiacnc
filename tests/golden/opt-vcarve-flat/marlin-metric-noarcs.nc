; Summary, written by PutiaCNC
; Zero:                   XY0 = lower-left corner of stock, Z0 = top surface
; Spindle (!):            Not run by the program: it stops -M0- to ask you to start it at the
; speed shown, and again before a tool change and at the end to stop it.
; There is no work coordinate system: jog to the zero of the job and set
; it with G92 X0 Y0 Z0 first.
; Tools:                  90 deg V-bit, 3 mm flat end mill. No tool change.
; Pauses:                 The program stops 4 times with the spindle off: 'Start the spindle at
; 18000 rpm, then resume', 'Stop the spindle and change tool to 3 mm,
; then touch off Z 0 and resume', 'Start the spindle at 18000 rpm, then
; resume', 'Stop the spindle, then resume'. Resume it when you are
; ready; the spindle starts again by itself.
; Cutting:                Down to Z -2 mm. 4877 mm of cutting, about 4 min 3 s in all.
; End:                    Lifts to Z 5 mm, goes to X0 Y0.
; PutiaCNC - Marlin (no spindle control)
; Stock 100 x 80 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface
G21 G90
; Marlin: jog the tool to the zero of the job and set it there with G92 X0 Y0 Z0 before you run this file
; Spindle: by hand. The program stops to ask you to start and stop it
G0 Z5
; Tool: 90 deg V-bit
M0 Start the spindle at 18000 rpm, then resume
; Operation 1: vcarve, tool 12 mm, 90 deg
G0 X20.3 Y20.3
; Pass 1
G1 Z-0.3 F600
G1 F1800
G1 Y59.7
G1 X79.7
G1 Y20.3
G1 X20.3
G0 Z1
G0 X20.6 Y20.6
; Pass 2
G1 Z-0.6 F600
G1 F1800
G1 Y59.4
G1 X79.4
G1 Y20.6
G1 X20.6
G0 Z1
G0 X20.9 Y20.9
; Pass 3
G1 Z-0.9 F600
G1 F1800
G1 Y59.1
G1 X79.1
G1 Y20.9
G1 X20.9
G0 Z1
G0 X21.2 Y21.2
; Pass 4
G1 Z-1.2 F600
G1 F1800
G1 Y58.8
G1 X78.8
G1 Y21.2
G1 X21.2
G0 Z1
G0 X21.5 Y21.5
; Pass 5
G1 Z-1.5 F600
G1 F1800
G1 Y58.5
G1 X78.5
G1 Y21.5
G1 X21.5
G0 Z1
G0 X21.8 Y21.8
; Pass 6
G1 Z-1.8 F600
G1 F1800
G1 Y58.2
G1 X78.2
G1 Y21.8
G1 X21.8
G0 Z1
G0 X22 Y22
; Pass 7
G1 Z-2 F600
G1 F1800
G1 Y58
G1 X78
G1 Y22
G1 X22
G0 Z1
; Pass 8
G1 Z-2 F600
G1 F1800
G1 Y23.5
G1 X22.036 Y23.172
G1 X22.144 Y22.859
G1 X22.317 Y22.578
G1 X22.547 Y22.342
G1 X22.824 Y22.161
G1 X23.133 Y22.046
G1 X23.5 Y22
G1 X22
G0 Z1
G0 Y58
; Pass 9
G1 Z-2 F600
G1 F1800
G1 X23.5
G1 X23.172 Y57.964
G1 X22.859 Y57.856
G1 X22.578 Y57.683
G1 X22.342 Y57.453
G1 X22.161 Y57.176
G1 X22.046 Y56.867
G1 X22 Y56.5
G1 Y58
G0 Z1
G0 X76.5 Y22
; Pass 10
G1 Z-2 F600
G1 F1800
G1 X76.828 Y22.036
G1 X77.141 Y22.144
G1 X77.422 Y22.317
G1 X77.658 Y22.547
G1 X77.839 Y22.824
G1 X77.954 Y23.133
G1 X78 Y23.5
G1 Y22
G1 X76.5
G0 Z1
G0 X77.964 Y56.828
; Pass 11
G1 Z-2 F600
G1 F1800
G1 X77.856 Y57.141
G1 X77.683 Y57.422
G1 X77.453 Y57.658
G1 X77.176 Y57.839
G1 X76.867 Y57.954
G1 X76.5 Y58
G1 X78
G1 Y56.5
G1 X77.964 Y56.828
G0 Z1
G0 X22.15 Y22.15
; Pass 12
G1 Z-2 F600
G1 F1800
G1 Y22.562
G1 X22.44 Y22.237
G1 X22.566 Y22.15
G1 X22.15
G0 Z1
G0 Y57.85
; Pass 13
G1 Z-2 F600
G1 F1800
G1 X22.562
G1 X22.237 Y57.56
G1 X22.15 Y57.434
G1 Y57.85
G0 Z1
G0 X77.56 Y57.763
; Pass 14
G1 Z-2 F600
G1 F1800
G1 X77.434 Y57.85
G1 X77.85
G1 Y57.438
G1 X77.56 Y57.763
G0 Z1
G0 X77.438 Y22.15
; Pass 15
G1 Z-2 F600
G1 F1800
G1 X77.763 Y22.44
G1 X77.85 Y22.566
G1 Y22.15
G1 X77.438
G0 Z1
G0 X22.225 Y22.225
; Pass 16
G1 Z-2 F600
G1 F1800
G1 Y22.35
G1 X22.347 Y22.225
G1 X22.225
G0 Z1
G0 Y57.775
; Pass 17
G1 Z-2 F600
G1 F1800
G1 X22.35
G1 X22.225 Y57.653
G1 Y57.775
G0 Z1
G0 X77.65 Y22.225
; Pass 18
G1 Z-2 F600
G1 F1800
G1 X77.775 Y22.347
G1 Y22.225
G1 X77.65
G0 Z1
G0 X77.653 Y57.775
; Pass 19
G1 Z-2 F600
G1 F1800
G1 X77.775
G1 Y57.65
G1 X77.653 Y57.775
G0 Z5
M0 Stop the spindle and change tool to 3 mm, then touch off Z 0 and resume
; Tool: 3 mm flat end mill
M0 Start the spindle at 18000 rpm, then resume
; Operation 1: V-carve, flat floor, tool 3 mm
G0 X23.5 Y23.5
G0 Z0.5
G1 Z0 F500
; Pass 1
G1 F1600
G1 Y56.5 Z-0.192
G1 X76.5 Z-0.5
G1 Y23.5 Z-0.692
G1 X23.5 Z-1
; Pass 1, levelling lap
G1 Y56.5
G1 X76.5
G1 Y23.5
G1 X23.5
; Pass 1
G1 X24.7 Y24.7
G1 Y55.3
G1 X75.3
G1 Y24.7
G1 X24.7
G1 X25.9 Y25.9
G1 Y54.1
G1 X74.1
G1 Y25.9
G1 X25.9
G1 X27.1 Y27.1
G1 Y52.9
G1 X72.9
G1 Y27.1
G1 X27.1
G1 X28.3 Y28.3
G1 X28.3
G1 Y51.7
G1 X71.7
G1 Y28.3
G1 X28.3
G1 X29.5 Y29.5
G1 Y50.5
G1 X70.5
G1 Y29.5
G1 X29.5
G1 X30.7 Y30.7
G1 Y49.3
G1 X69.3
G1 Y30.7
G1 X30.7
G1 X31.9 Y31.9
G1 Y48.1
G1 X68.1
G1 Y31.9
G1 X31.9
G1 X33.1 Y33.1
G1 Y46.9
G1 X66.9
G1 Y33.1
G1 X33.1
G1 X34.3 Y34.3
G1 Y45.7
G1 X65.7
G1 Y34.3
G1 X34.3
G1 X35.5 Y35.5
G1 Y44.5
G1 X64.5
G1 Y35.5
G1 X35.5
G1 X36.7 Y36.7
G1 Y43.3
G1 X63.3
G1 Y36.7
G1 X36.7
G1 X37.9 Y37.9
G1 Y42.1
G1 X62.1
G1 Y37.9
G1 X37.9
G1 X39.1 Y39.1
G1 Y40.9
G1 X60.9
G1 Y39.1
G1 X39.1
G0 Z5
G0 X23.5 Y23.5
G0 Z0.5
G1 Z0 F500
G1 Z-1
; Pass 2
G1 F1600
G1 Y56.5 Z-1.192
G1 X76.5 Z-1.5
G1 Y23.5 Z-1.692
G1 X23.5 Z-2
; Pass 2, levelling lap
G1 Y56.5
G1 X76.5
G1 Y23.5
G1 X23.5
; Pass 2
G1 X24.7 Y24.7
G1 Y55.3
G1 X75.3
G1 Y24.7
G1 X24.7
G1 X25.9 Y25.9
G1 Y54.1
G1 X74.1
G1 Y25.9
G1 X25.9
G1 X27.1 Y27.1
G1 Y52.9
G1 X72.9
G1 Y27.1
G1 X27.1
G1 X28.3 Y28.3
G1 X28.3
G1 Y51.7
G1 X71.7
G1 Y28.3
G1 X28.3
G1 X29.5 Y29.5
G1 Y50.5
G1 X70.5
G1 Y29.5
G1 X29.5
G1 X30.7 Y30.7
G1 Y49.3
G1 X69.3
G1 Y30.7
G1 X30.7
G1 X31.9 Y31.9
G1 Y48.1
G1 X68.1
G1 Y31.9
G1 X31.9
G1 X33.1 Y33.1
G1 Y46.9
G1 X66.9
G1 Y33.1
G1 X33.1
G1 X34.3 Y34.3
G1 Y45.7
G1 X65.7
G1 Y34.3
G1 X34.3
G1 X35.5 Y35.5
G1 Y44.5
G1 X64.5
G1 Y35.5
G1 X35.5
G1 X36.7 Y36.7
G1 Y43.3
G1 X63.3
G1 Y36.7
G1 X36.7
G1 X37.9 Y37.9
G1 Y42.1
G1 X62.1
G1 Y37.9
G1 X37.9
G1 X39.1 Y39.1
G1 Y40.9
G1 X60.9
G1 Y39.1
G1 X39.1
G0 Z5
M0 Stop the spindle, then resume
G0 X0 Y0
; End of program