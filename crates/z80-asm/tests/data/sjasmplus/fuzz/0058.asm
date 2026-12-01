        org $8000
        SET 5,L
        LD D,IYL
        LD SP,$D120
        LD ($DB74),SP
        LD H,(IX-$06)
        AND IYH
