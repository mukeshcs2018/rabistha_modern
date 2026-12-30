CREATE TABLE addresses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    label TEXT NOT NULL DEFAULT '',
    recipient_name TEXT NOT NULL,
    phone TEXT NOT NULL,
    line1 TEXT NOT NULL,
    line2 TEXT,
    landmark TEXT,
    city TEXT NOT NULL,
    state TEXT NOT NULL,
    pincode TEXT NOT NULL,
    country TEXT NOT NULL DEFAULT 'IN',
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT addresses_label_chk CHECK (label = BTRIM(label) AND char_length(label) <= 60),
    CONSTRAINT addresses_recipient_chk CHECK (
        BTRIM(recipient_name) <> '' AND recipient_name = BTRIM(recipient_name) AND char_length(recipient_name) <= 120
    ),
    CONSTRAINT addresses_phone_chk CHECK (phone ~ '^[0-9+][0-9 -]{8,19}$'),
    CONSTRAINT addresses_line1_chk CHECK (
        BTRIM(line1) <> '' AND line1 = BTRIM(line1) AND char_length(line1) <= 200
    ),
    CONSTRAINT addresses_line2_chk CHECK (
        line2 IS NULL OR (BTRIM(line2) <> '' AND line2 = BTRIM(line2) AND char_length(line2) <= 200)
    ),
    CONSTRAINT addresses_landmark_chk CHECK (
        landmark IS NULL OR (BTRIM(landmark) <> '' AND landmark = BTRIM(landmark) AND char_length(landmark) <= 160)
    ),
    CONSTRAINT addresses_city_chk CHECK (
        BTRIM(city) <> '' AND city = BTRIM(city) AND char_length(city) <= 100
    ),
    CONSTRAINT addresses_state_chk CHECK (
        BTRIM(state) <> '' AND state = BTRIM(state) AND char_length(state) <= 100
    ),
    CONSTRAINT addresses_pincode_chk CHECK (pincode ~ '^[1-9][0-9]{5}$'),
    CONSTRAINT addresses_country_in_chk CHECK (country = 'IN')
);

CREATE INDEX addresses_user_id_idx ON addresses (user_id, created_at DESC);
CREATE UNIQUE INDEX addresses_default_per_user_uq
    ON addresses (user_id)
    WHERE is_default = TRUE;
