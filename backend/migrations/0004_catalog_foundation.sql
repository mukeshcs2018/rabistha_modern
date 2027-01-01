CREATE TABLE categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    sort_order INT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT categories_slug_chk CHECK (
        slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND char_length(slug) <= 80
    ),
    CONSTRAINT categories_name_chk CHECK (
        BTRIM(name) <> '' AND name = BTRIM(name) AND char_length(name) <= 100
    )
);

CREATE UNIQUE INDEX categories_slug_uq ON categories (slug);
CREATE UNIQUE INDEX categories_name_lower_uq ON categories (LOWER(name));

CREATE TABLE products (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    category_id UUID NOT NULL REFERENCES categories(id) ON DELETE RESTRICT,
    slug TEXT NOT NULL,
    title TEXT NOT NULL,
    subtitle TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    fabric TEXT NOT NULL DEFAULT '',
    embroidery TEXT NOT NULL DEFAULT '',
    allow_custom_size BOOLEAN NOT NULL DEFAULT FALSE,
    is_featured BOOLEAN NOT NULL DEFAULT FALSE,
    status TEXT NOT NULL DEFAULT 'draft',

    -- Legal Metrology / India e-commerce required disclosures (all required before publishing)
    generic_name TEXT NOT NULL DEFAULT '',
    net_quantity SMALLINT NOT NULL DEFAULT 1,
    material TEXT NOT NULL DEFAULT '',
    care_instructions TEXT NOT NULL DEFAULT '',
    country_of_origin TEXT NOT NULL DEFAULT 'India',
    manufacturer_details TEXT NOT NULL DEFAULT '',
    consumer_care_contact TEXT NOT NULL DEFAULT '',
    manufacture_month_year TEXT NOT NULL DEFAULT '',
    hsn_code TEXT NOT NULL DEFAULT '',

    published_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT products_slug_chk CHECK (
        slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND char_length(slug) <= 140
    ),
    CONSTRAINT products_title_chk CHECK (
        BTRIM(title) <> '' AND title = BTRIM(title) AND char_length(title) <= 180
    ),
    CONSTRAINT products_status_chk CHECK (status IN ('draft', 'published', 'archived')),
    CONSTRAINT products_net_qty_chk CHECK (net_quantity >= 1 AND net_quantity <= 20),
    CONSTRAINT products_hsn_chk CHECK (hsn_code = '' OR hsn_code ~ '^[0-9]{4,8}$'),
    CONSTRAINT products_published_at_chk CHECK (status <> 'published' OR published_at IS NOT NULL)
);

CREATE UNIQUE INDEX products_slug_uq ON products (slug);
CREATE INDEX products_category_status_pub_idx
    ON products (category_id, status, published_at DESC, id DESC);
CREATE INDEX products_status_featured_pub_idx
    ON products (status, is_featured DESC, published_at DESC, id DESC);

CREATE TABLE product_slug_redirects (
    old_slug TEXT PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT product_slug_redirects_slug_chk CHECK (
        old_slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$' AND char_length(old_slug) <= 140
    )
);

CREATE INDEX product_slug_redirects_product_idx ON product_slug_redirects (product_id);

CREATE TABLE product_variants (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    sku TEXT NOT NULL,
    color_name TEXT NOT NULL,
    color_hex TEXT NOT NULL,
    size_code TEXT NOT NULL,
    price_paise BIGINT NOT NULL,
    mrp_paise BIGINT NOT NULL,
    stock_qty INT NOT NULL DEFAULT 0,
    reserved_qty INT NOT NULL DEFAULT 0,
    weight_grams INT NOT NULL DEFAULT 500,
    length_cm INT,
    width_cm INT,
    height_cm INT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT variants_sku_chk CHECK (
        BTRIM(sku) <> '' AND sku = BTRIM(sku) AND char_length(sku) <= 64
    ),
    CONSTRAINT variants_color_name_chk CHECK (
        BTRIM(color_name) <> '' AND color_name = BTRIM(color_name) AND char_length(color_name) <= 60
    ),
    CONSTRAINT variants_color_hex_chk CHECK (color_hex ~ '^#[0-9A-Fa-f]{6}$'),
    CONSTRAINT variants_size_code_chk CHECK (
        size_code IN ('XS', 'S', 'M', 'L', 'XL', 'XXL', 'FREE')
    ),
    CONSTRAINT variants_price_positive_chk CHECK (price_paise > 0),
    CONSTRAINT variants_mrp_ge_price_chk CHECK (mrp_paise >= price_paise),
    CONSTRAINT variants_ambiguous_gst_band_chk CHECK (
        price_paise < 262501 OR price_paise > 295000
    ),
    CONSTRAINT variants_stock_non_neg_chk CHECK (
        stock_qty >= 0 AND reserved_qty >= 0 AND reserved_qty <= stock_qty
    ),
    CONSTRAINT variants_weight_positive_chk CHECK (weight_grams > 0 AND weight_grams <= 50000),
    CONSTRAINT variants_dims_positive_chk CHECK (
        (length_cm IS NULL OR length_cm > 0)
        AND (width_cm IS NULL OR width_cm > 0)
        AND (height_cm IS NULL OR height_cm > 0)
    )
);

CREATE UNIQUE INDEX variants_sku_lower_uq ON product_variants (LOWER(sku));
CREATE UNIQUE INDEX variants_product_color_size_uq
    ON product_variants (product_id, LOWER(color_name), size_code);
CREATE INDEX variants_product_active_idx
    ON product_variants (product_id, is_active, sort_order ASC);

CREATE TABLE variant_price_history (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    variant_id UUID NOT NULL REFERENCES product_variants(id) ON DELETE CASCADE,
    price_paise BIGINT NOT NULL CHECK (price_paise > 0),
    recorded_by UUID REFERENCES users(id) ON DELETE SET NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX variant_price_history_lookup_idx
    ON variant_price_history (variant_id, recorded_at DESC);
