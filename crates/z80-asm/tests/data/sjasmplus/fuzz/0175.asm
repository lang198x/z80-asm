        org $8000
        JP M,$19F6
        OR IYL
        LD IXH,E
        BIT 3,E
        BIT 5,A
        RL C
