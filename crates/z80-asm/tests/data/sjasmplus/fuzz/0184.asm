        org $8000
        SWAPNIB
        LD (IY+$36),E
        RRC (IY-$46)
        RES 0,L
        IN L,(C)
        LD IXL,A
