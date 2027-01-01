CREATE TABLE shipping_settings (
    id SMALLINT PRIMARY KEY DEFAULT 1,
    origin_pincode TEXT NOT NULL,
    origin_label TEXT NOT NULL DEFAULT 'Jaipur Atelier',
    volumetric_divisor INT NOT NULL DEFAULT 5000,
    free_shipping_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    free_shipping_threshold_paise BIGINT NOT NULL DEFAULT 0,
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT shipping_settings_singleton_chk CHECK (id = 1),
    CONSTRAINT shipping_settings_origin_pincode_chk CHECK (origin_pincode ~ '^[1-9][0-9]{5}$'),
    CONSTRAINT shipping_settings_origin_label_chk CHECK (
        BTRIM(origin_label) <> ''
        AND origin_label = BTRIM(origin_label)
        AND char_length(origin_label) <= 100
    ),
    CONSTRAINT shipping_settings_volumetric_div_chk CHECK (
        volumetric_divisor >= 1000 AND volumetric_divisor <= 20000
    ),
    CONSTRAINT shipping_settings_free_threshold_chk CHECK (free_shipping_threshold_paise >= 0)
);

CREATE TABLE shipping_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    zone_code TEXT NOT NULL,
    zone_name TEXT NOT NULL,
    base_500g_paise BIGINT NOT NULL DEFAULT 0,
    extra_500g_paise BIGINT NOT NULL DEFAULT 0,
    free_shipping_threshold_paise BIGINT,
    min_delivery_days INT NOT NULL,
    max_delivery_days INT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INT NOT NULL DEFAULT 0,
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT shipping_rates_zone_code_chk CHECK (zone_code ~ '^[a-z0-9_]{2,32}$'),
    CONSTRAINT shipping_rates_zone_name_chk CHECK (
        BTRIM(zone_name) <> ''
        AND zone_name = BTRIM(zone_name)
        AND char_length(zone_name) <= 80
    ),
    CONSTRAINT shipping_rates_base_non_neg_chk CHECK (base_500g_paise >= 0),
    CONSTRAINT shipping_rates_extra_non_neg_chk CHECK (extra_500g_paise >= 0),
    CONSTRAINT shipping_rates_threshold_non_neg_chk CHECK (
        free_shipping_threshold_paise IS NULL OR free_shipping_threshold_paise >= 0
    ),
    CONSTRAINT shipping_rates_days_chk CHECK (
        min_delivery_days >= 1
        AND max_delivery_days >= min_delivery_days
        AND max_delivery_days <= 30
    )
);

CREATE UNIQUE INDEX shipping_rates_zone_code_uq ON shipping_rates (zone_code);
CREATE INDEX shipping_rates_sort_idx ON shipping_rates (sort_order ASC, zone_name ASC);

CREATE TABLE pincodes (
    pincode TEXT PRIMARY KEY,
    city TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT '',
    zone_id UUID NOT NULL REFERENCES shipping_rates(id) ON DELETE RESTRICT,
    is_serviceable BOOLEAN NOT NULL DEFAULT TRUE,
    blocked_reason TEXT NOT NULL DEFAULT '',
    base_500g_override_paise BIGINT,
    extra_500g_override_paise BIGINT,
    delivery_days_override_min INT,
    delivery_days_override_max INT,
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT pincodes_format_chk CHECK (pincode ~ '^[1-9][0-9]{5}$'),
    CONSTRAINT pincodes_city_chk CHECK (city = BTRIM(city) AND char_length(city) <= 100),
    CONSTRAINT pincodes_state_chk CHECK (state = BTRIM(state) AND char_length(state) <= 100),
    CONSTRAINT pincodes_blocked_reason_chk CHECK (
        blocked_reason = BTRIM(blocked_reason) AND char_length(blocked_reason) <= 240
    ),
    CONSTRAINT pincodes_base_override_chk CHECK (
        base_500g_override_paise IS NULL OR base_500g_override_paise >= 0
    ),
    CONSTRAINT pincodes_extra_override_chk CHECK (
        extra_500g_override_paise IS NULL OR extra_500g_override_paise >= 0
    ),
    CONSTRAINT pincodes_days_override_chk CHECK (
        (delivery_days_override_min IS NULL AND delivery_days_override_max IS NULL)
        OR (
            delivery_days_override_min IS NOT NULL
            AND delivery_days_override_max IS NOT NULL
            AND delivery_days_override_min >= 1
            AND delivery_days_override_max >= delivery_days_override_min
            AND delivery_days_override_max <= 30
        )
    )
);

CREATE INDEX pincodes_zone_idx ON pincodes (zone_id);
CREATE INDEX pincodes_serviceable_idx ON pincodes (is_serviceable, pincode);

-- Dynamic default shipping configuration: launch free shipping (threshold = 0 paise)
INSERT INTO shipping_settings (
    id, origin_pincode, origin_label, volumetric_divisor,
    free_shipping_enabled, free_shipping_threshold_paise
)
VALUES (1, '302001', 'Jaipur Atelier', 5000, TRUE, 0)
ON CONFLICT (id) DO NOTHING;

INSERT INTO shipping_rates (
    zone_code, zone_name, base_500g_paise, extra_500g_paise,
    free_shipping_threshold_paise, min_delivery_days, max_delivery_days, is_active, sort_order
)
VALUES
    ('local', 'Local City', 0, 0, NULL, 2, 3, TRUE, 1),
    ('regional', 'Regional India', 0, 0, NULL, 3, 5, TRUE, 2),
    ('metro', 'Metro Cities', 0, 0, NULL, 3, 5, TRUE, 3),
    ('rest_of_india', 'Rest of India', 0, 0, NULL, 4, 7, TRUE, 4),
    ('remote_northeast', 'Northeast, J&K & Islands', 0, 0, NULL, 6, 9, TRUE, 5)
ON CONFLICT (zone_code) DO NOTHING;

INSERT INTO pincodes (pincode, city, state, zone_id, is_serviceable, blocked_reason)
SELECT seed.pincode, seed.city, seed.state, sr.id, seed.is_serviceable, seed.blocked_reason
FROM (
    VALUES
        ('302001', 'Jaipur', 'Rajasthan', 'local', TRUE, ''),
        ('302004', 'Jaipur', 'Rajasthan', 'local', TRUE, ''),
        ('301001', 'Alwar', 'Rajasthan', 'regional', TRUE, ''),
        ('305001', 'Ajmer', 'Rajasthan', 'regional', TRUE, ''),
        ('342001', 'Jodhpur', 'Rajasthan', 'regional', TRUE, ''),
        ('313001', 'Udaipur', 'Rajasthan', 'regional', TRUE, ''),
        ('110001', 'New Delhi', 'Delhi', 'metro', TRUE, ''),
        ('122001', 'Gurugram', 'Haryana', 'metro', TRUE, ''),
        ('201301', 'Noida', 'Uttar Pradesh', 'metro', TRUE, ''),
        ('400001', 'Mumbai', 'Maharashtra', 'metro', TRUE, ''),
        ('411001', 'Pune', 'Maharashtra', 'metro', TRUE, ''),
        ('560001', 'Bengaluru', 'Karnataka', 'metro', TRUE, ''),
        ('600001', 'Chennai', 'Tamil Nadu', 'metro', TRUE, ''),
        ('700001', 'Kolkata', 'West Bengal', 'metro', TRUE, ''),
        ('500001', 'Hyderabad', 'Telangana', 'metro', TRUE, ''),
        ('380001', 'Ahmedabad', 'Gujarat', 'regional', TRUE, ''),
        ('395001', 'Surat', 'Gujarat', 'regional', TRUE, ''),
        ('462001', 'Bhopal', 'Madhya Pradesh', 'rest_of_india', TRUE, ''),
        ('226001', 'Lucknow', 'Uttar Pradesh', 'rest_of_india', TRUE, ''),
        ('800001', 'Patna', 'Bihar', 'rest_of_india', TRUE, ''),
        ('751001', 'Bhubaneswar', 'Odisha', 'rest_of_india', TRUE, ''),
        ('682001', 'Kochi', 'Kerala', 'rest_of_india', TRUE, ''),
        ('781001', 'Guwahati', 'Assam', 'remote_northeast', TRUE, ''),
        ('795001', 'Imphal', 'Manipur', 'remote_northeast', TRUE, ''),
        ('180001', 'Jammu', 'Jammu & Kashmir', 'remote_northeast', TRUE, ''),
        ('190001', 'Srinagar', 'Jammu & Kashmir', 'remote_northeast', TRUE, ''),
        ('744301', 'Campbell Bay', 'Andaman & Nicobar Islands', 'remote_northeast', FALSE, 'Courier service temporarily suspended to remote island pincodes.')
) AS seed(pincode, city, state, zone_code, is_serviceable, blocked_reason)
JOIN shipping_rates sr ON sr.zone_code = seed.zone_code
ON CONFLICT (pincode) DO NOTHING;
