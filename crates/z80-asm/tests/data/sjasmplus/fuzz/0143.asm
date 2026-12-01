        org $8000
        JP PE,$57AE
        LD L,(IX-$0F)
        AND (IY-$13)
        SLL E
        JP PE,$1D3D
        CP IYL
