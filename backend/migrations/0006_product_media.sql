CREATE TABLE product_media (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    color_name TEXT,
    status TEXT NOT NULL DEFAULT 'processing',
    error_message TEXT NOT NULL DEFAULT '',
    alt_text TEXT NOT NULL DEFAULT '',
    is_primary BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order INT NOT NULL DEFAULT 0,
    original_mime TEXT NOT NULL,
    width INT,
    height INT,
    sm_path TEXT,
    md_path TEXT,
    lg_path TEXT,
    og_path TEXT,
    lg_bytes BIGINT,
    created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT product_media_status_chk CHECK (
        status IN ('processing', 'ready', 'failed')
    ),
    CONSTRAINT product_media_color_chk CHECK (
        color_name IS NULL
        OR (BTRIM(color_name) <> '' AND color_name = BTRIM(color_name) AND char_length(color_name) <= 60)
    ),
    CONSTRAINT product_media_alt_len_chk CHECK (char_length(alt_text) <= 220),
    CONSTRAINT product_media_mime_chk CHECK (
        original_mime IN ('image/jpeg', 'image/png', 'image/webp')
    ),
    CONSTRAINT product_media_ready_paths_chk CHECK (
        status <> 'ready'
        OR (
            width > 0 AND height > 0
            AND sm_path IS NOT NULL
            AND md_path IS NOT NULL
            AND lg_path IS NOT NULL
            AND og_path IS NOT NULL
            AND lg_bytes > 0
        )
    )
);

CREATE INDEX product_media_product_order_idx
    ON product_media (product_id, status, sort_order ASC, created_at ASC, id ASC);

CREATE UNIQUE INDEX product_media_primary_per_product_color_uq
    ON product_media (product_id, COALESCE(LOWER(color_name), ''))
    WHERE is_primary = TRUE;
