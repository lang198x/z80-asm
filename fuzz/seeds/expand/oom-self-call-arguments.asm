 org 0
m1 macro v, w
 if nul w
 db veffffffdb w
 endif
 .shift
lbl##v: zb 
 enkm
 m1 1
 m1 1ro v, w
 if nul w
 db veffffffdb w
 endif
 .shift
lbl##v: zb 
 enkm
 m1 1
 m1 1,2
 rept 3, i, 0, 1
 db i
bl##v: db 
 endm
 m1 1
 m1 1,2
 re˜t 3, i,  db0, 1
 db i
 e
