CREATE TABLE store_return_settings (
    id SMALLINT PRIMARY KEY DEFAULT 1,
    return_window_days INT NOT NULL DEFAULT 3,
    max_photos_per_return SMALLINT NOT NULL DEFAULT 5,
    updated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT store_return_settings_singleton_chk CHECK (id = 1),
    CONSTRAINT store_return_settings_window_chk CHECK (return_window_days BETWEEN 1 AND 30),
    CONSTRAINT store_return_settings_max_photos_chk CHECK (max_photos_per_return BETWEEN 1 AND 10)
);

INSERT INTO store_return_settings (id, return_window_days, max_photos_per_return)
VALUES (1, 3, 5)
ON CONFLICT (id) DO NOTHING;

CREATE TABLE return_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_number TEXT NOT NULL,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    status TEXT NOT NULL,
    reason_category TEXT NOT NULL,
    customer_note TEXT NOT NULL,
    admin_decision_reason TEXT NOT NULL DEFAULT '',
    restock_items BOOLEAN NOT NULL DEFAULT FALSE,
    shipping_refund_paise BIGINT NOT NULL DEFAULT 0,
    refund_id UUID REFERENCES refunds(id) ON DELETE SET NULL,
    decided_by UUID REFERENCES users(id) ON DELETE SET NULL,
    requested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT return_requests_number_chk CHECK (return_number ~ '^RET-[0-9]{8}-[A-Z0-9]{6,10}$'),
    CONSTRAINT return_requests_status_chk CHECK (
        status IN ('requested', 'approved', 'rejected', 'completed')
    ),
    CONSTRAINT return_requests_reason_chk CHECK (
        reason_category IN ('defective', 'torn')
    ),
    CONSTRAINT return_requests_note_chk CHECK (
        char_length(BTRIM(customer_note)) BETWEEN 5 AND 1000
    ),
    CONSTRAINT return_requests_shipping_refund_chk CHECK (shipping_refund_paise >= 0)
);

CREATE UNIQUE INDEX return_requests_number_uq ON return_requests (return_number);
CREATE INDEX return_requests_order_idx ON return_requests (order_id, created_at DESC);
CREATE INDEX return_requests_user_idx ON return_requests (user_id, created_at DESC);
CREATE INDEX return_requests_status_idx ON return_requests (status, created_at ASC);

CREATE TABLE return_request_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    return_request_id UUID NOT NULL REFERENCES return_requests(id) ON DELETE CASCADE,
    order_item_id UUID NOT NULL REFERENCES order_items(id) ON DELETE RESTRICT,
    quantity INT NOT NULL,
    restock_qty INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT return_request_items_qty_chk CHECK (quantity > 0),
    CONSTRAINT return_request_items_restock_chk CHECK (
        restock_qty >= 0 AND restock_qty <= quantity
    )
);

CREATE UNIQUE INDEX return_request_items_req_item_uq
    ON return_request_items (return_request_id, order_item_id);
CREATE INDEX return_request_items_order_item_idx
    ON return_request_items (order_item_id);

CREATE TABLE return_photos (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    return_request_id UUID REFERENCES return_requests(id) ON DELETE CASCADE,
    storage_key TEXT NOT NULL,
    storage_provider TEXT NOT NULL,
    content_type TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    verified BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT return_photos_storage_key_chk CHECK (
        BTRIM(storage_key) <> '' AND storage_key = BTRIM(storage_key)
    ),
    CONSTRAINT return_photos_provider_chk CHECK (storage_provider IN ('local', 'r2')),
    CONSTRAINT return_photos_mime_chk CHECK (
        content_type IN ('image/jpeg', 'image/png', 'image/webp')
    ),
    CONSTRAINT return_photos_byte_size_chk CHECK (byte_size BETWEEN 1 AND 10485760)
);

CREATE UNIQUE INDEX return_photos_storage_key_uq ON return_photos (storage_key);
CREATE INDEX return_photos_request_idx ON return_photos (return_request_id, created_at ASC);
CREATE INDEX return_photos_staged_idx ON return_photos (user_id, order_id, created_at DESC);
