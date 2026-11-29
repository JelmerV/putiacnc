(Summary, written by PutiaCNC)
(Zero:                   XY0 = lower-left corner of stock, Z0 = top surface, in G54)
(Start:                  Starts the spindle at 18000 rpm and waits 2 s, then moves to X30.214)
(                        Y10.502.)
(Tools:                  3 mm flat end mill. No tool change.)
(Pauses:                 The program stops 1 time with the spindle off: 'move X10 Y2 away'.)
(                        Resume it when you are ready; the spindle starts again by itself.)
(Cutting:                Down to Z -1 mm. 122 mm of cutting, about 12 s in all.)
(End:                    Lifts to Z 5 mm, stops the spindle, goes to X0 Y0.)
(PutiaCNC - Mach3 / LinuxCNC)
(Stock 60 x 40 x 6 mm; XY0 = lower-left corner of stock, Z0 = top surface)
G21 G90 G17 G94
G40 G49 G80
G54
G0 Z5
T1 M6 (Tool 1: 3 mm flat end mill)
M3 S18000
G4 P2
(Operation 1: outside, tool 3 mm)
G0 X30.214 Y10.502
G0 Z0.5
G1 Z0 F500
(Pass 1)
G1 Z-1
G1 F1600
G3 X30.733 Y29.472 I-0.214 J9.498
G3 X29.267 Y10.528 I-0.733 J-9.472
G1 X30.214 Y10.502
G0 Z5
M5
M0 (move X10 Y2 away)
M3 S18000
G4 P2
(Operation 2: outside, tool 3 mm)
G0 Z0.5
G1 Z0 F500
(Pass 1)
G1 Z-1
G1 F1600
G3 X30.733 Y29.472 I-0.214 J9.498
G3 X29.267 Y10.528 I-0.733 J-9.472
G1 X30.214 Y10.502
G0 Z5
M5
G0 X0 Y0
M30