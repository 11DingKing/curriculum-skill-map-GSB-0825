//! OpenAPI 3.1 specification served at `/openapi.json`.
//!
//! Built as a static [`serde_json::Value`] to avoid an extra codegen
//! dependency while still producing valid machine-readable docs.

use serde_json::{Value, json};

pub fn spec() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Curriculum Skill Map API",
            "version": "0.1.0",
            "description": "Versioned curriculum-to-competency mapping service for smart-manufacturing programmes.",
            "license": { "name": "MIT" }
        },
        "paths": {
            "/health": {
                "get": {
                    "summary": "Liveness probe",
                    "responses": { "200": { "description": "Service is healthy" } }
                }
            },
            "/api/versions": {
                "get": {
                    "summary": "List all catalog versions",
                    "responses": {
                        "200": { "description": "Array of catalog versions" }
                    }
                },
                "post": {
                    "summary": "Create a new draft catalog version",
                    "description": "Validates both graphs for reference completeness and acyclicity before storing.",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/CatalogInput" } } } },
                    "responses": {
                        "201": { "description": "Draft version created" },
                        "422": { "description": "Graph validation failed" }
                    }
                }
            },
            "/api/versions/{id}": {
                "get": {
                    "summary": "Get a single catalog version",
                    "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } } ],
                    "responses": {
                        "200": { "description": "The catalog version" },
                        "404": { "description": "Not found" }
                    }
                }
            },
            "/api/versions/{id}/publish": {
                "post": {
                    "summary": "Publish a draft version (idempotent conflict protection)",
                    "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } } ],
                    "responses": {
                        "200": { "description": "Version published" },
                        "404": { "description": "Not found" },
                        "409": { "description": "Already published" }
                    }
                }
            },
            "/api/versions/{id}/derive": {
                "post": {
                    "summary": "Derive a new draft from a published version",
                    "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } } ],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/CatalogInput" } } } },
                    "responses": {
                        "201": { "description": "Derived draft created" },
                        "404": { "description": "Parent not found" },
                        "409": { "description": "Parent not published" }
                    }
                }
            },
            "/api/versions/{id}/coverage": {
                "get": {
                    "summary": "Get coverage report (per-skill courses, gaps, practice ratio)",
                    "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } } ],
                    "responses": { "200": { "description": "Coverage report" } }
                }
            },
            "/api/diff": {
                "get": {
                    "summary": "Compare two catalog versions",
                    "parameters": [
                        { "name": "from", "in": "query", "required": true, "schema": { "type": "string" } },
                        { "name": "to", "in": "query", "required": true, "schema": { "type": "string" } }
                    ],
                    "responses": { "200": { "description": "Version diff" } }
                }
            },
            "/openapi.json": {
                "get": {
                    "summary": "This OpenAPI specification",
                    "responses": { "200": { "description": "OpenAPI JSON" } }
                }
            }
        },
        "components": {
            "schemas": {
                "CatalogInput": {
                    "type": "object",
                    "required": ["label", "skills", "roles", "courses", "role_skill_edges", "skill_prereq_edges", "course_skill_mappings"],
                    "properties": {
                        "label": { "type": "string" },
                        "derived_from": { "type": ["string", "null"] },
                        "skills": { "type": "array", "items": { "type": "object" } },
                        "roles": { "type": "array", "items": { "type": "object" } },
                        "courses": { "type": "array", "items": { "type": "object" } },
                        "standards": { "type": "array", "items": { "type": "object" } },
                        "role_skill_edges": { "type": "array", "items": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 } },
                        "skill_prereq_edges": { "type": "array", "items": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 } },
                        "course_skill_mappings": { "type": "array", "items": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 } }
                    }
                }
            }
        }
    })
}
