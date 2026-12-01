        org $8000
        RES 1,(IX-$78)
        RES 0,(IY-$2D)
        LD B,L
        LD (IX-$73),H
        RL D
        LD C,IYH
