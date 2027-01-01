CREATE TABLE store_tax_settings (
    id SMALLINT PRIMARY KEY DEFAULT 1,
    legal_name TEXT NOT NULL,
    gstin TEXT,
    registered_address TEXT NOT NULL,
    seller_state_name TEXT NOT NULL,
    seller_state_code TEXT NOT NULL,
    default_hsn_code TEXT NOT NULL,
    invoice_prefix TEXT NOT NULL DEFAULT 'RBS',
    shipping_tax_mode TEXT NOT NULL DEFAULT 'exempt',
    custom_work_tax_mode TEXT NOT NULL DEFAULT 'included_in_garment',
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT store_tax_settings_singleton_chk CHECK (id = 1),
    CONSTRAINT store_tax_settings_legal_name_chk CHECK (
        BTRIM(legal_name) <> ''
        AND legal_name = BTRIM(legal_name)
        AND char_length(legal_name) <= 160
    ),
    CONSTRAINT store_tax_settings_gstin_chk CHECK (
        gstin IS NULL OR gstin ~ '^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$'
    ),
    CONSTRAINT store_tax_settings_address_chk CHECK (
        BTRIM(registered_address) <> ''
        AND registered_address = BTRIM(registered_address)
        AND char_length(registered_address) <= 300
    ),
    CONSTRAINT store_tax_settings_state_name_chk CHECK (
        BTRIM(seller_state_name) <> ''
        AND seller_state_name = BTRIM(seller_state_name)
        AND char_length(seller_state_name) <= 80
    ),
    CONSTRAINT store_tax_settings_state_code_chk CHECK (seller_state_code ~ '^[0-9]{2}$'),
    CONSTRAINT store_tax_settings_hsn_chk CHECK (default_hsn_code ~ '^[0-9]{4,8}$'),
    CONSTRAINT store_tax_settings_invoice_prefix_chk CHECK (invoice_prefix ~ '^[A-Z0-9]{2,6}$'),
    CONSTRAINT store_tax_settings_shipping_mode_chk CHECK (
        shipping_tax_mode IN ('exempt', 'flat_5', 'flat_18', 'match_highest_garment')
    ),
    CONSTRAINT store_tax_settings_custom_mode_chk CHECK (
        custom_work_tax_mode IN ('included_in_garment', 'separate_18')
    )
);

CREATE TABLE tax_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    rule_code TEXT NOT NULL,
    title TEXT NOT NULL,
    hsn_code TEXT NOT NULL,
    threshold_taxable_paise BIGINT NOT NULL,
    lower_rate_bps INT NOT NULL,
    upper_rate_bps INT NOT NULL,
    effective_from TIMESTAMPTZ NOT NULL,
    effective_to TIMESTAMPTZ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT tax_rates_rule_code_chk CHECK (rule_code ~ '^[a-z0-9_]{2,40}$'),
    CONSTRAINT tax_rates_title_chk CHECK (
        BTRIM(title) <> ''
        AND title = BTRIM(title)
        AND char_length(title) <= 120
    ),
    CONSTRAINT tax_rates_hsn_chk CHECK (hsn_code ~ '^[0-9]{4,8}$'),
    CONSTRAINT tax_rates_threshold_chk CHECK (threshold_taxable_paise >= 0),
    CONSTRAINT tax_rates_lower_rate_chk CHECK (lower_rate_bps >= 0 AND lower_rate_bps <= 4000),
    CONSTRAINT tax_rates_upper_rate_chk CHECK (
        upper_rate_bps >= lower_rate_bps AND upper_rate_bps <= 4000
    ),
    CONSTRAINT tax_rates_effective_window_chk CHECK (
        effective_to IS NULL OR effective_to > effective_from
    )
);

CREATE UNIQUE INDEX tax_rates_rule_code_uq ON tax_rates (rule_code);
CREATE INDEX tax_rates_effective_idx ON tax_rates (is_active, effective_from DESC, effective_to);

INSERT INTO store_tax_settings (
    id,
    legal_name,
    gstin,
    registered_address,
    seller_state_name,
    seller_state_code,
    default_hsn_code,
    invoice_prefix,
    shipping_tax_mode,
    custom_work_tax_mode
)
VALUES (
    1,
    'Rabistha (Legal Name Pending Confirmation)',
    NULL,
    'Jaipur, Rajasthan, India (Address Pending Confirmation)',
    'Rajasthan',
    '08',
    '6204',
    'RBS',
    'exempt',
    'included_in_garment'
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO tax_rates (
    rule_code,
    title,
    hsn_code,
    threshold_taxable_paise,
    lower_rate_bps,
    upper_rate_bps,
    effective_from,
    effective_to,
    is_active
)
VALUES (
    'garment_default',
    'Women Garments GST (5% up to Rs 2,500 taxable, 18% above)',
    '6204',
    250000,
    500,
    1800,
    TIMESTAMPTZ '2026-01-01 00:00:00+05:30',
    NULL,
    TRUE
)
ON CONFLICT (rule_code) DO NOTHING;
