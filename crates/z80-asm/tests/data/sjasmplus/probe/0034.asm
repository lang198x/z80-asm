 STRUCT In
p BYTE 5
q BYTE 6
 ENDS
 STRUCT Out
h BYTE 1
i In
t BYTE 9
 ENDS
a Out { $11, {$22, $33}, $44 }
b Out { $11, $22, $33, $44 }
c Out { $11, {$22}, $44 }
d Out { $11, {}, $44 }
e Out { $11, {,$33}, $44 }
f Out { {$22}, $44 }
g Out $11, {$22, $33}, $44
h Out {
 $11,
 {$22,
 $33}
}
 ld hl,a.i
 ld hl,a.i.q
