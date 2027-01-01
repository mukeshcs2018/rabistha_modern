CREATE TABLE carts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID REFERENCES users(id) ON DELETE CASCADE,
    guest_token_hash BYTEA,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT carts_owner_xor_chk CHECK (
        (user_id IS NOT NULL AND guest_token_hash IS NULL)
        OR (user_id IS NULL AND guest_token_hash IS NOT NULL)
    ),
    CONSTRAINT carts_guest_hash_len_chk CHECK (
        guest_token_hash IS NULL OR octet_length(guest_token_hash) = 32
    )
);

CREATE UNIQUE INDEX carts_user_uq
    ON carts (user_id)
    WHERE user_id IS NOT NULL;
CREATE UNIQUE INDEX carts_guest_token_uq
    ON carts (guest_token_hash)
    WHERE guest_token_hash IS NOT NULL;
CREATE INDEX carts_expires_at_idx ON carts (expires_at);

CREATE TABLE cart_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    cart_id UUID NOT NULL REFERENCES carts(id) ON DELETE CASCADE,
    variant_id UUID NOT NULL REFERENCES product_variants(id) ON DELETE CASCADE,
    quantity INT NOT NULL,
    is_custom_size BOOLEAN NOT NULL DEFAULT FALSE,
    custom_measurements JSONB,
    custom_note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT cart_items_qty_chk CHECK (quantity >= 1 AND quantity <= 10),
    CONSTRAINT cart_items_custom_measurements_chk CHECK (
        (is_custom_size = FALSE AND custom_measurements IS NULL AND custom_note = '')
        OR (
            is_custom_size = TRUE
            AND custom_measurements IS NOT NULL
            AND jsonb_typeof(custom_measurements) = 'object'
        )
    ),
    CONSTRAINT cart_items_custom_note_chk CHECK (
        char_length(custom_note) <= 300 AND custom_note = BTRIM(custom_note)
    )
);

CREATE UNIQUE INDEX cart_items_standard_variant_uq
    ON cart_items (cart_id, variant_id)
    WHERE is_custom_size = FALSE;
CREATE INDEX cart_items_cart_created_idx
    ON cart_items (cart_id, created_at ASC, id ASC);
CREATE INDEX cart_items_variant_idx ON cart_items (variant_id);

CREATE TABLE customer_measurements (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    bust_in DOUBLE PRECISION NOT NULL,
    waist_in DOUBLE PRECISION NOT NULL,
    hip_in DOUBLE PRECISION NOT NULL,
    shoulder_in DOUBLE PRECISION NOT NULL,
    sleeve_length_in DOUBLE PRECISION NOT NULL,
    top_length_in DOUBLE PRECISION NOT NULL,
    bottom_length_in DOUBLE PRECISION NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT customer_measurements_label_chk CHECK (
        BTRIM(label) <> '' AND label = BTRIM(label) AND char_length(label) <= 80
    ),
    CONSTRAINT customer_measurements_bust_chk CHECK (bust_in >= 24.0 AND bust_in <= 66.0),
    CONSTRAINT customer_measurements_waist_chk CHECK (waist_in >= 20.0 AND waist_in <= 62.0),
    CONSTRAINT customer_measurements_hip_chk CHECK (hip_in >= 26.0 AND hip_in <= 70.0),
    CONSTRAINT customer_measurements_shoulder_chk CHECK (shoulder_in >= 11.0 AND shoulder_in <= 24.0),
    CONSTRAINT customer_measurements_sleeve_chk CHECK (sleeve_length_in >= 3.0 AND sleeve_length_in <= 30.0),
    CONSTRAINT customer_measurements_top_chk CHECK (top_length_in >= 12.0 AND top_length_in <= 65.0),
    CONSTRAINT customer_measurements_bottom_chk CHECK (bottom_length_in >= 14.0 AND bottom_length_in <= 55.0)
);

CREATE UNIQUE INDEX customer_measurements_user_label_uq
    ON customer_measurements (user_id, LOWER(label));
CREATE INDEX customer_measurements_user_idx
    ON customer_measurements (user_id, updated_at DESC, id DESC);

CREATE TABLE wishlists (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    preferred_variant_id UUID REFERENCES product_variants(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (user_id, product_id)
);

CREATE INDEX wishlists_user_created_idx ON wishlists (user_id, created_at DESC);
